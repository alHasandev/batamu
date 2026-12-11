use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env};

#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database::from_env(env);

    database
        .add_connection(
            "postgres",
            ConnectionConfig::new("postgres://portal_tamu:portal_tamu_secret@127.0.0.1:5433/portal_tamu"),
        )
        .apply_env(env);

    database
}
