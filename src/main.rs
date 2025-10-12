use std::{
    env, error,
    ffi::OsStr,
    fs::{self, exists},
    path::Path,
};

use askama::Template;
use axum::{
    Form, Router, body,
    extract::{DefaultBodyLimit, Multipart},
    response::Html,
    routing::{get, post},
};
use dotenvy::{self, dotenv};
use reqwest;
use serde::{Deserialize, Serialize};
use serde_json;
use tower_http::trace::{self, TraceLayer};
use tracing::{Level, info};

static PORT: &str = "4000";
static OMDB_BASE_URL: &str = "https://omdbapi.com";

#[derive(Template)]
#[template(path = "home.html")]
struct HomeTemplate<'a> {
    movie: MovieData,
    status: Option<&'a str>,
}

#[derive(Template)]
#[template(path = "partials/search_results.html")]
struct SearchResultsTemplate {
    results: Vec<MovieData>,
}

#[derive(Template)]
#[template(path = "partials/movie_form.html")]
struct MovieFormTemplate {
    movie: MovieData,
}

#[tokio::main]
async fn main() {
    dotenv().unwrap();
    tracing_subscriber::fmt().with_target(false).pretty().init();
    // SimpleLogger::new().init().unwrap();

    let app = Router::new()
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(trace::DefaultMakeSpan::new().level(Level::INFO))
                .on_response(trace::DefaultOnResponse::new().level(Level::INFO)),
        )
        .route("/", get(root))
        .route("/submit", post(submit))
        .route("/select_movie", post(select_movie))
        .route("/search", post(search))
        .layer(DefaultBodyLimit::max(30 * 1024 * 1024 * 1024)); // 30 GB limit

    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", PORT))
        .await
        .unwrap();
    info!("Starting server on port {}", PORT);
    axum::serve(listener, app).await.unwrap();
}

async fn root() -> Html<String> {
    info!("/root");
    let template = HomeTemplate {
        movie: MovieData {
            title: "".to_string(),
            year: "".to_string(),
            poster: "".to_string(),
            imdb_id: "".to_string(),
        },
        status: None,
    };
    Html(template.render().unwrap())
}

#[derive(Deserialize)]
struct Search {
    term: String,
}

async fn search(Form(search): Form<Search>) -> Html<String> {
    info!("/search - {}", search.term);
    let results = load_movie_data(search.term).await;

    let template = SearchResultsTemplate { results: results };

    Html(template.render().unwrap())
}

#[derive(Deserialize)]
struct Select {
    movie_title: String,
    movie_year: String,
}

async fn select_movie(Form(select): Form<Select>) -> Html<String> {
    info!(
        "/select_movie - {} ({})",
        select.movie_title, select.movie_year
    );
    let template = MovieFormTemplate {
        movie: MovieData {
            title: select.movie_title,
            year: select.movie_year,
            poster: "".to_string(),
            imdb_id: "".to_string(),
        },
    };

    Html(template.render().unwrap())
}

fn save_file(
    title: String,
    year: String,
    filename: String,
    data: body::Bytes,
) -> Result<(), Box<dyn error::Error>> {
    info!(
        "save_file - {} ({}) /{} ({})",
        title,
        year,
        filename,
        data.len()
    );
    let target_dir = env::var("TARGET_DIR")?;
    let extension = Path::new(&filename)
        .extension()
        .and_then(OsStr::to_str)
        .unwrap();
    let file_path = &Path::new(&target_dir).join(format!("{} ({})", &title, &year));
    let title = &title.replace(" ", "_");

    if !exists(file_path)? {
        fs::create_dir_all(file_path)?;
    }

    fs::write(
        format!(
            "{}/{} ({}).{}",
            file_path.to_string_lossy(),
            title,
            &year,
            &extension
        ),
        data,
    )?;

    Ok(())
}

async fn submit(mut multipart: Multipart) -> Html<String> {
    info!("/submit");
    let mut title = "".to_string();
    let mut year = "".to_string();
    let mut data = body::Bytes::new();
    let mut filename = "".to_string();

    while let Some(field) = multipart.next_field().await.unwrap() {
        let field_name = field.name().unwrap().to_string();
        let field_filename = field.file_name().unwrap_or_default().to_string();
        let field_data = field.bytes().await.unwrap();

        match field_name.as_str() {
            "title" => title = String::from_utf8(field_data.to_vec()).unwrap(),
            "year" => year = String::from_utf8(field_data.to_vec()).unwrap(),
            "file" => {
                data = field_data;
                filename = field_filename;
            }
            _ => panic!("Invalid form field"),
        }
    }

    let status = match save_file(title, year, filename, data) {
        Ok(_) => "Uploaded!!".to_string(),
        Err(error) => error.to_string(),
    };

    let template = HomeTemplate {
        movie: MovieData {
            title: "".to_string(),
            year: "".to_string(),
            poster: "".to_string(),
            imdb_id: "".to_string(),
        },
        status: Some(status.as_str()),
    };
    Html(template.render().unwrap())
}

#[derive(Serialize, Deserialize, Debug)]
struct MovieData {
    #[serde(rename = "Title")]
    title: String,
    #[serde(rename = "Year")]
    year: String,
    #[serde(rename = "Poster")]
    poster: String,
    #[serde(rename = "imdbID")]
    imdb_id: String,
}

#[derive(Serialize, Deserialize)]
struct MovieSearchResults {
    #[serde(rename = "Search")]
    search: Vec<MovieData>,
}

async fn fetch_movie_data(search_term: String) -> Result<String, reqwest::Error> {
    let omdb_api_key = env::var("OMDB_API_KEY").unwrap();
    let params = [("s", search_term), ("apikey", omdb_api_key.to_string())];
    let url = reqwest::Url::parse_with_params(OMDB_BASE_URL, params).unwrap();
    reqwest::get(url).await?.text().await
}

async fn load_movie_data(search_term: String) -> Vec<MovieData> {
    if search_term.len() != 0 {
        let res = fetch_movie_data(search_term).await.unwrap();
        let res: Result<MovieSearchResults, serde_json::Error> = serde_json::from_str(&res);

        match res {
            Ok(data) => data.search,
            Err(_) => vec![],
        }
    } else {
        vec![]
    }
}
