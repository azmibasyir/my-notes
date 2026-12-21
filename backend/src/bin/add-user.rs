//! Creates accounts, resets passwords, and repairs ownership from the
//! terminal. The API exposes the same operations to the owner, but this tool
//! works when nobody can log in.
//!
//! Usage:
//!   add-user --username <name> [--display-name <name>] [--make-owner]
//!   add-user --username <name> --reset-password
//!
//! The password is read from the first line of stdin. Prefer a hidden prompt:
//!   read -rs PASSWORD && printf '%s\n' "$PASSWORD" | cargo run --bin add-user -- ...

use std::io::{BufRead, IsTerminal};

use anyhow::{Context, Result as AnyResult, bail};
use my_notes_api::{
    config::Config,
    db,
    identity::{clean_display_name, clean_password, clean_username},
    password::hash_password,
};
use uuid::Uuid;

#[tokio::main]
async fn main() -> AnyResult<()> {
    let args = parse_args()?;
    let config = Config::load()?;
    let pool = db::connect(&config).await?;

    let username = clean_username(&args.username).map_err(anyhow::Error::msg)?;
    let existing: Option<(String, bool)> =
        sqlx::query_as("SELECT id, is_owner FROM users WHERE lower(username) = lower(?)")
            .bind(&username)
            .fetch_optional(&pool)
            .await?;

    if let Some((_, is_owner)) = &existing
        && !args.reset_password
        && !args.make_owner
    {
        bail!(
            "user {username:?} already exists (owner: {is_owner}); use --reset-password or --make-owner"
        );
    }

    let password_hash = if existing.is_none() || args.reset_password {
        let password = read_password()?;
        let password = clean_password(&password).map_err(anyhow::Error::msg)?;
        Some(
            tokio::task::spawn_blocking(move || hash_password(&password))
                .await
                .context("password hashing task failed")??,
        )
    } else {
        None
    };

    let user_id = match (&existing, password_hash) {
        (Some((id, _)), Some(password_hash)) => {
            sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
                .bind(&password_hash)
                .bind(id)
                .execute(&pool)
                .await?;
            sqlx::query("DELETE FROM sessions WHERE user_id = ?")
                .bind(id)
                .execute(&pool)
                .await?;
            println!("password updated for {username}; existing sessions revoked");
            id.clone()
        }
        (Some((id, _)), None) => id.clone(),
        (None, password_hash) => {
            let password_hash =
                password_hash.context("password is required when creating an account")?;
            let display_name = match args.display_name.as_deref() {
                Some(raw) => clean_display_name(raw).map_err(anyhow::Error::msg)?,
                None => username.clone(),
            };
            let id = Uuid::new_v4().to_string();
            sqlx::query(
                "INSERT INTO users (id, username, display_name, password_hash, is_owner, role, created_at)
                 VALUES (?, ?, ?, ?, 0, 'member', ?)",
            )
            .bind(&id)
            .bind(&username)
            .bind(&display_name)
            .bind(&password_hash)
            .bind(now_iso())
            .execute(&pool)
            .await?;
            println!("created user {username} ({display_name})");
            id
        }
    };

    if args.make_owner {
        // Keep a single owner: demote everybody else, promote the target, and
        // let it claim legacy rows that have no owner yet.
        sqlx::query("UPDATE users SET is_owner = 0, role = CASE WHEN role = 'owner' THEN 'member' ELSE role END WHERE id <> ?")
            .bind(&user_id)
            .execute(&pool)
            .await?;
        sqlx::query(
            "UPDATE users SET is_owner = 1, role = 'owner', disabled_at = NULL WHERE id = ?",
        )
        .bind(&user_id)
        .execute(&pool)
        .await?;
        db::backfill_owner(&pool, &user_id).await?;
        println!("{username} is now the owner");
    }

    Ok(())
}

struct Args {
    username: String,
    display_name: Option<String>,
    make_owner: bool,
    reset_password: bool,
}

fn parse_args() -> AnyResult<Args> {
    let mut username = None;
    let mut display_name = None;
    let mut make_owner = false;
    let mut reset_password = false;

    let mut iter = std::env::args().skip(1);
    while let Some(argument) = iter.next() {
        match argument.as_str() {
            "--username" => {
                username = Some(iter.next().context("--username needs a value")?);
            }
            "--display-name" => {
                display_name = Some(iter.next().context("--display-name needs a value")?);
            }
            "--make-owner" => make_owner = true,
            "--reset-password" => reset_password = true,
            "-h" | "--help" => {
                print_usage();
                std::process::exit(0);
            }
            other => bail!("unknown argument {other:?}; try --help"),
        }
    }

    let username = username.context("--username is required")?;
    Ok(Args {
        username,
        display_name,
        make_owner,
        reset_password,
    })
}

fn print_usage() {
    println!(
        "Usage:
  add-user --username <name> [--display-name <name>] [--make-owner]
  add-user --username <name> --reset-password

The password is read from the first line of stdin. Example with a hidden prompt:
  read -rs PASSWORD && printf '%s\\n' \"$PASSWORD\" | cargo run --bin add-user -- --username alice"
    );
}

/// Reads exactly one line and strips the trailing newline. Other whitespace is
/// part of the password.
fn read_password() -> AnyResult<String> {
    if std::io::stdin().is_terminal() {
        eprintln!("Password (visible input; pipe from `read -rs` to hide it):");
    }
    let mut raw = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut raw)
        .context("failed to read password from stdin")?;
    let password = raw.trim_end_matches(['\r', '\n']).to_owned();
    if password.is_empty() {
        bail!("no password provided on stdin");
    }
    Ok(password)
}

fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
