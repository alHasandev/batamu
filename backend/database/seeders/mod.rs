mod demo;

pub use demo::*;

use laravel::db::seeder;

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    demo::seed_demo_portal().await
}
