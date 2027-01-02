//! One loopback API for the official CLI, the browser and optional imports.
use crate::{
    cli::{market, BundleSelection, Engine, Profile},
    connector, exchange, inventory, master, merchant, planner, recipes,
    server::connect,
    stats, update,
};
use axum::{
    extract::{rejection::JsonRejection, DefaultBodyLimit, Query, Request, State},
    http::{header, HeaderValue, Method, StatusCode, Uri},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use rusqlite::{Connection, OptionalExtension};
use rust_embed::RustEmbed;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Arc};
use tokio::sync::{watch, Mutex};

#[derive(RustEmbed)]
#[folder = "web/"]
struct Assets;

#[derive(Clone)]
struct App {
    cli: Arc<Engine>,
    updater: Arc<update::Updater>,
    path: PathBuf,
    config: PathBuf,
    stop: watch::Sender<bool>,
    connector_lock: Arc<Mutex<()>>,
}

impl App {
    async fn database<T: Send + 'static>(
        &self,
        task: impl FnOnce(&mut Connection) -> Result<T, String> + Send + 'static,
    ) -> Result<T, Failure> {
        let path = self.path.clone();
        tokio::task::spawn_blocking(move || {
            let mut db = connect(&path).map_err(Failure::internal)?;
            task(&mut db).map_err(Failure::invalid)
        })
        .await
        .map_err(|_| Failure::internal("DB 작업을 마치지 못했습니다."))?
    }
    async fn store(&self, payload: Value) -> ApiResult {
        Ok(Json(
            self.database(move |db| inventory::sync(db, &payload))
                .await?,
        ))
    }

    async fn mcp(&self, read: bool) -> Result<Value, Failure> {
        let _guard = self.connector_lock.try_lock().map_err(|_| {
            Failure(
                StatusCode::CONFLICT,
                "공식 커넥터 조회가 이미 진행 중입니다.".into(),
            )
        })?;
        connector::request(&self.config, read)
            .await
            .map_err(Failure::invalid)
    }
}

struct Failure(StatusCode, String);
impl Failure {
    fn invalid(message: impl Into<String>) -> Self {
        Self(StatusCode::UNPROCESSABLE_ENTITY, message.into())
    }
    fn internal(message: impl Into<String>) -> Self {
        Self(StatusCode::INTERNAL_SERVER_ERROR, message.into())
    }
}
impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"detail":self.1}))).into_response()
    }
}
type ApiResult = Result<Json<Value>, Failure>;
type Body = Result<Json<Value>, JsonRejection>;

fn payload(body: Body) -> Result<Value, Failure> {
    body.map(|Json(value)| value).map_err(|e| {
        Failure(
            e.status(),
            if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
                "입력 용량은 최대 32 MiB입니다."
            } else {
                "JSON 본문의 형식을 확인하세요."
            }
            .into(),
        )
    })
}

pub fn router(path: PathBuf, port: u16, stop: watch::Sender<bool>) -> Router {
    router_with_cli(path, port, stop, Arc::new(Engine::new()))
}

pub(crate) fn router_with_cli(
    path: PathBuf,
    port: u16,
    stop: watch::Sender<bool>,
    cli: Arc<Engine>,
) -> Router {
    let app = App {
        cli,
        updater: update::Updater::start(),
        config: path.with_file_name("connector.json"),
        path,
        stop,
        connector_lock: Arc::new(Mutex::new(())),
    };
    Router::new()
        .route("/api/session", get(session))
        .route("/api/cli/status", get(cli_status))
        .route("/api/cli/check", post(cli_check))
        .route("/api/cli/capabilities", get(cli_capabilities))
        .route("/api/cli/overview", get(cli_overview))
        .route("/api/cli/bundle", post(cli_bundle))
        .route("/api/cli/works", post(works))
        .route("/api/cli/realm", post(realm))
        .route("/api/cli/weight", post(weight))
        .route("/api/recipes", get(recipe_list))
        .route("/api/recipes/save", post(save_recipe))
        .route("/api/recipes/remove", post(remove_recipe))
        .route("/api/recipes/import", post(import_recipes))
        .route("/api/plan", post(plan))
        .route("/api/merchant/{operation}", post(merchant_action))
        .route("/api/stats/{operation}", post(stats_action))
        .route("/api/trends", get(trends))
        .route("/api/market", get(market_cache))
        .route("/api/market/prices", post(market_prices))
        .route("/api/market/detail", post(market_detail))
        .route("/api/update", get(update_status))
        .route("/api/update/check", post(update_check))
        .route("/api/update/install", post(update_install))
        .route("/api/sync/cli", post(cli_sync))
        .route("/api/master", get(master_data))
        .route("/api/master/sync", post(sync_master))
        .route("/api/sync", post(sync))
        .route("/api/sync/preview", post(preview))
        .route("/api/sync/csv", post(csv_preview))
        .route("/api/mcp/tools", post(tools))
        .route("/api/mcp/sync", post(direct))
        .route("/api/sync/direct", post(cli_sync))
        .route("/api/inventory", get(stock))
        .route("/api/history", get(history))
        .route("/api/inventory.csv", get(export))
        .route("/api/shutdown", post(shutdown))
        .fallback(get(asset))
        .layer(DefaultBodyLimit::max(32 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(port, local_only))
        .with_state(app)
}

async fn local_only(State(port): State<u16>, req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    let authority = req.uri().authority().map(|a| a.as_str()).unwrap_or(host);
    let origin = req.headers().get(header::ORIGIN);
    if !(host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}"))
        || authority != host
        || origin.is_some_and(|o| o.as_bytes() != format!("http://{host}").as_bytes())
    {
        return Failure(StatusCode::FORBIDDEN, "로컬 앱에서 요청해 주세요.".into()).into_response();
    }
    if req.method() == Method::POST
        && !req
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| {
                v.split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .eq_ignore_ascii_case("application/json")
            })
    {
        return Failure(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "application/json 본문이 필요합니다.".into(),
        )
        .into_response();
    }
    let mut response = next.run(req).await;
    let h = response.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'none'",
        ),
    );
    response
}

async fn asset(uri: Uri) -> Response {
    let name = if uri.path() == "/" {
        "index.html"
    } else {
        uri.path().trim_start_matches('/')
    };
    let mime = match name.rsplit('.').next() {
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("html") => "text/html; charset=utf-8",
        Some("svg") => "image/svg+xml",
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    match Assets::get(name) {
        Some(file) => ([(header::CONTENT_TYPE, mime)], file.data.into_owned()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn session(State(app): State<App>) -> ApiResult {
    let path = app.config.clone();
    let cli = app.cli.status();
    let data=app.database(move|db|{
        let (mcp_configured,mcp_ready)=connector::availability(&path);
        let tx=db.transaction().map_err(|_|"재고 상태를 조회하지 못했습니다.")?;
        let latest=tx.query_row("SELECT id,character_id FROM sync_runs ORDER BY id DESC LIMIT 1",[],|r|
            Ok(json!({"id":r.get::<_,i64>(0)?,"character_id":r.get::<_,i64>(1)?})))
            .optional().map_err(|_|"최근 동기화 기록을 확인하지 못했습니다.")?;
        let characters=inventory::characters(&tx)?;
        Ok(json!({"characters":characters,"latest":latest,"connected":cli["state"]=="connected",
            "direct":cli["inventory_ready"],"mcp_configured":mcp_configured,"mcp_ready":mcp_ready}))
    }).await?;
    Ok(Json(data))
}

async fn sync(State(app): State<App>, body: Body) -> ApiResult {
    app.store(payload(body)?).await
}

async fn cli_status(State(app): State<App>) -> Json<Value> {
    Json(app.cli.status())
}

async fn cli_check(State(app): State<App>, Json(_): Json<Empty>) -> Json<Value> {
    Json(app.cli.check().await)
}

async fn works(State(app): State<App>, Json(_): Json<Empty>) -> ApiResult {
    app.cli.works().await.map(Json).map_err(Failure::invalid)
}
async fn realm(State(app): State<App>, Json(_): Json<Empty>) -> ApiResult {
    app.cli.realm().await.map(Json).map_err(Failure::invalid)
}
async fn weight(State(app): State<App>, Json(_): Json<Empty>) -> ApiResult {
    app.cli.weight().await.map(Json).map_err(Failure::invalid)
}
async fn recipe_list(State(app): State<App>) -> ApiResult {
    app.database(|db| recipes::read(db)).await.map(Json)
}
async fn save_recipe(State(app): State<App>, body: Body) -> ApiResult {
    let recipe = payload(body)?;
    app.database(move |db| recipes::save(db, &recipe))
        .await
        .map(Json)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecipeId {
    id: String,
}
async fn remove_recipe(State(app): State<App>, Json(item): Json<RecipeId>) -> ApiResult {
    app.database(move |db| recipes::remove(db, &item.id))
        .await
        .map(Json)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecipeTable {
    text: String,
    apply: bool,
}
async fn import_recipes(State(app): State<App>, Json(input): Json<RecipeTable>) -> ApiResult {
    app.database(move |db| recipes::import(db, &input.text, input.apply))
        .await
        .map(Json)
}
async fn plan(State(app): State<App>, body: Body) -> ApiResult {
    let req: planner::Request = serde_json::from_value(payload(body)?)
        .map_err(|_| Failure::invalid("목표 레시피, 수량, 시설 레벨과 슬롯을 확인하세요."))?;
    app.database(move |db| planner::calculate(db, &req))
        .await
        .map(Json)
}

async fn stats_action(
    State(app): State<App>,
    axum::extract::Path(operation): axum::extract::Path<String>,
    body: Body,
) -> ApiResult {
    let task = match operation.as_str() {
        "read" => stats::read,
        "rate" => stats::rate,
        "rate-history" => stats::rate_history,
        "import" => stats::import,
        "delta" => stats::delta,
        "observe" => stats::observe,
        "cancel" => stats::cancel,
        _ => {
            return Err(Failure(
                StatusCode::NOT_FOUND,
                "등록되지 않은 통계 작업입니다.".into(),
            ))
        }
    };
    let data = payload(body)?;
    if !data.is_object() {
        return Err(Failure::invalid("통계 요청은 JSON 객체로 입력하세요."));
    }
    app.database(move |db| task(db, &data)).await.map(Json)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TrendsQuery {
    character_id: i64,
    days: Option<i64>,
    item: Option<String>,
    item_id: Option<i64>,
}

async fn trends(
    State(app): State<App>,
    query: Result<Query<TrendsQuery>, axum::extract::rejection::QueryRejection>,
) -> ApiResult {
    let Query(q) =
        query.map_err(|_| Failure::invalid("캐릭터, 조회 기간 및 품목 조건을 확인하세요."))?;
    app.database(move |db| {
        inventory::trends::read(db, q.character_id, q.days, q.item.as_deref(), q.item_id)
    })
    .await
    .map(Json)
}

async fn merchant_action(
    State(app): State<App>,
    axum::extract::Path(operation): axum::extract::Path<String>,
    body: Body,
) -> ApiResult {
    let data = payload(body)?;
    let task = match operation.as_str() {
        "read" => merchant::read,
        "save" => merchant::save,
        "remove" => merchant::remove,
        "record" => merchant::record,
        "import" => merchant::import,
        "settings" => merchant::settings,
        _ => {
            return Err(Failure(
                StatusCode::NOT_FOUND,
                "등록되지 않은 작업입니다.".into(),
            ))
        }
    };
    app.database(move |db| task(db, &data)).await.map(Json)
}

async fn market_cache(State(app): State<App>) -> ApiResult {
    app.database(|db| market::read(db)).await.map(Json)
}
async fn market_prices(State(app): State<App>, body: Body) -> ApiResult {
    let query = payload(body)?;
    let _guard = app.cli.syncing.try_lock().map_err(|_| {
        Failure(
            StatusCode::CONFLICT,
            "다른 CLI 조회가 진행 중입니다.".into(),
        )
    })?;
    let report = app
        .cli
        .market_prices(&query)
        .await
        .map_err(Failure::invalid)?;
    app.database(move |db| market::save(db, &report))
        .await
        .map(Json)
}
async fn market_detail(State(app): State<App>, body: Body) -> ApiResult {
    let query = payload(body)?;
    let _guard = app.cli.syncing.try_lock().map_err(|_| {
        Failure(
            StatusCode::CONFLICT,
            "다른 CLI 조회가 진행 중입니다.".into(),
        )
    })?;
    let entry = app.database(move |db| market::entry(db, &query)).await?;
    let report = app
        .cli
        .market_detail(&entry)
        .await
        .map_err(Failure::invalid)?;
    app.database(move |db| market::save(db, &report))
        .await
        .map(Json)
}

async fn update_status(State(app): State<App>) -> Json<Value> {
    Json(app.updater.check(false).await)
}
async fn update_check(State(app): State<App>, Json(_): Json<Empty>) -> Json<Value> {
    Json(app.updater.check(true).await)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Install {
    version: String,
}
async fn update_install(State(app): State<App>, Json(input): Json<Install>) -> ApiResult {
    app.updater
        .install(input.version, app.stop.clone())
        .await
        .map_err(Failure::invalid)?;
    Ok(Json(json!({"status":"restarting"})))
}

async fn cli_capabilities(State(app): State<App>) -> ApiResult {
    let data = app.cli.capabilities().ok_or_else(|| {
        Failure(
            StatusCode::NOT_FOUND,
            "연결 후 지원 명령 목록이 준비되면 확인할 수 있습니다.".into(),
        )
    })?;
    Ok(Json((*data).clone()))
}

async fn cli_overview(State(app): State<App>) -> ApiResult {
    app.cli.overview().map(Json).map_err(Failure::invalid)
}

// Bundle requests never reach App::store. Only selection IDs are accepted.
async fn cli_bundle(State(app): State<App>, body: Body) -> Result<Response, Failure> {
    let selection: BundleSelection = serde_json::from_value(payload(body)?)
        .map_err(|_| Failure::invalid("목록에서 조회할 명령을 선택하세요."))?;
    let _guard = app.cli.syncing.try_lock().map_err(|_| {
        Failure(
            StatusCode::CONFLICT,
            "다른 CLI 조회가 진행 중입니다.".into(),
        )
    })?;
    let bundle = app.cli.bundle(&selection).await.map_err(Failure::invalid)?;
    Ok((
        [(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"cli-bundle.json\"",
        )],
        Json(bundle),
    )
        .into_response())
}

async fn cli_sync(State(app): State<App>, body: Body) -> ApiResult {
    let data = payload(body)?;
    let object = data
        .as_object()
        .ok_or_else(|| Failure::invalid("저장 대상은 JSON 객체로 입력하세요."))?;
    let profile: Option<Profile> = if object.is_empty() {
        None
    } else {
        Some(
            serde_json::from_value(data)
                .map_err(|_| Failure::invalid("계정 별칭, 서버, 캐릭터만 입력하세요."))?,
        )
    };
    let _guard = app.cli.syncing.try_lock().map_err(|_| {
        Failure(
            StatusCode::CONFLICT,
            "이미 재고를 조회하고 있습니다.".into(),
        )
    })?;
    let read = app
        .cli
        .read_stock(profile)
        .await
        .map_err(Failure::invalid)?;
    let mut result = app
        .database(move |db| inventory::sync_with_gold(db, &read.payload, read.gold))
        .await?;
    if let Some(message) = read.warning {
        result["warning"] = message.into();
    }
    Ok(Json(result))
}

async fn master_data(State(app): State<App>) -> ApiResult {
    Ok(Json(app.database(|db| master::read(db)).await?))
}

async fn sync_master(State(app): State<App>, Json(_): Json<Empty>) -> ApiResult {
    let _guard = app.cli.syncing.try_lock().map_err(|_| {
        Failure(
            StatusCode::CONFLICT,
            "다른 CLI 조회가 진행 중입니다.".into(),
        )
    })?;
    let read = app.cli.read_master().await.map_err(Failure::invalid)?;
    let mut result = app
        .database(move |db| master::save(db, read.craft, read.alter))
        .await?;
    if let Some(warnings) = result["warnings"].as_array_mut() {
        warnings.extend(read.warnings.into_iter().map(Value::String));
    }
    Ok(Json(result))
}
async fn preview(body: Body) -> ApiResult {
    let value = payload(body)?;
    inventory::validate(&value).map_err(Failure::invalid)?;
    Ok(Json(value))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sheet {
    account: String,
    server: String,
    character: String,
    text: String,
}

async fn csv_preview(body: Body) -> ApiResult {
    let s: Sheet = serde_json::from_value(payload(body)?)
        .map_err(|_| Failure::invalid("계정 별칭, 서버, 캐릭터와 표가 필요합니다."))?;
    let value = tokio::task::spawn_blocking(move || {
        exchange::parse_csv(&s.text, &s.account, &s.server, &s.character)
    })
    .await
    .map_err(|_| Failure::internal("표를 읽지 못했습니다."))?
    .map_err(Failure::invalid)?;
    inventory::validate(&value).map_err(Failure::invalid)?;
    Ok(Json(value))
}

#[derive(Deserialize)]
struct Selection {
    character_id: i64,
    run_id: Option<i64>,
}
async fn stock(State(app): State<App>, Query(s): Query<Selection>) -> ApiResult {
    Ok(Json(
        app.database(move |db| inventory::inventory(db, s.character_id, s.run_id))
            .await?,
    ))
}
async fn history(State(app): State<App>, Query(s): Query<Selection>) -> ApiResult {
    Ok(Json(
        app.database(move |db| inventory::history(db, s.character_id))
            .await?,
    ))
}
async fn export(State(app): State<App>, Query(s): Query<Selection>) -> Result<Response, Failure> {
    let bytes = app
        .database(move |db| {
            let profiles = inventory::characters(db)?;
            let owner = profiles
                .as_array()
                .and_then(|a| a.iter().find(|x| x["id"] == s.character_id))
                .ok_or("캐릭터를 찾을 수 없습니다.")?;
            let stock = inventory::inventory(db, s.character_id, s.run_id)?;
            exchange::export_csv(owner, &stock)
        })
        .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"inventory.csv\"",
            ),
        ],
        bytes,
    )
        .into_response())
}

// No requests from the browser can specify a process, URL, or arbitrary tool.
async fn tools(State(app): State<App>, Json(_): Json<Empty>) -> ApiResult {
    Ok(Json(app.mcp(false).await?))
}
async fn direct(State(app): State<App>, Json(_): Json<Empty>) -> ApiResult {
    app.store(app.mcp(true).await?).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}
async fn shutdown(State(app): State<App>, Json(_): Json<Empty>) -> ApiResult {
    if app.updater.busy() {
        return Err(Failure::invalid("업데이트 중입니다. 잠시 기다려 주세요."));
    }
    let _ = app.stop.send(true);
    Ok(Json(json!({"status":"stopping"})))
}
