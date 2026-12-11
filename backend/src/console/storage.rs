use aws_sdk_s3::Client;
use aws_sdk_s3::config::{Credentials, Region};
use laravel::config::filesystems::DiskConfig;
use laravel::console::{Console, command};
use laravel::storage;
use laravel::time::ToSpan;

/// Ensure the configured external S3 bucket is accessible and verify read/write/presign health.
#[command("storage:init")]
async fn storage_init(console: &mut Console) -> laravel::Result<()> {
    let s3 = {
        let config = laravel::config();
        match config.filesystems.disks.get("s3") {
            Some(DiskConfig::S3(disk)) => disk.clone(),
            _ => laravel::abort!(500, "Konfigurasi disk `s3` tidak ditemukan."),
        }
    };

    let mut loader = aws_config::defaults(aws_config::BehaviorVersion::latest()).region(Region::new(s3.region.clone()));
    if let Some(creds) = &s3.credentials {
        loader = loader.credentials_provider(Credentials::new(
            &creds.access_key,
            &creds.secret_key,
            creds.session_token.clone(),
            None,
            "storage-init",
        ));
    }

    let base = loader.load().await;
    let mut builder = aws_sdk_s3::config::Builder::from(&base).force_path_style(s3.path_style);
    if let Some(endpoint) = s3.endpoint.as_deref().map(str::trim).filter(|e| !e.is_empty()) {
        builder = builder.endpoint_url(endpoint);
    }

    let client = Client::from_conf(builder.build());
    if client.head_bucket().bucket(&s3.bucket).send().await.is_err() {
        if let Err(err) = client.create_bucket().bucket(&s3.bucket).send().await {
            console.line(format!(
                "Skipping bucket creation for `{}` ({err}); verifying object operations directly.",
                s3.bucket
            ));
        } else {
            console.line(format!("Created S3 bucket `{}`", s3.bucket));
        }
    } else {
        console.line(format!("S3 bucket `{}` already exists", s3.bucket));
    }

    let disk = storage::disk("s3")?;
    let probe_key = "healthcheck/storage-init-probe.txt";
    disk.put(probe_key, "ok").await?;
    let _url = disk.temporary_url(probe_key, 1.minutes()).await?;
    disk.delete(probe_key).await?;

    console.line("Verified external S3 Storage::disk(\"s3\") write/presign/delete.");
    Ok(())
}
