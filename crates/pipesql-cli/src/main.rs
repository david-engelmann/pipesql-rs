mod lsp;

use clap::{Parser, Subcommand, ValueEnum};
use pipesql_core::{
    check_script, compile, format_script, rewrite_script, CompileOptions, Dialect, PipeDialect,
};
use pipesql_exec::diff::{run_diff_suite_with_options, DiffOptions};
use pipesql_exec::LocalEngine;
use std::io::{IsTerminal, Read};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "pipesql",
    version,
    about = "Native Rust compiler and DataFusion query runner for SQL Pipe Syntax (|>)",
    after_long_help = "Exit codes:\n  0  Success\n  1  Syntax, dialect validation, format --check, or diff verification failure\n  2  Invalid arguments or I/O error"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, ValueEnum)]
enum CliDialect {
    Ansi,
    Datafusion,
    Duckdb,
}

impl From<CliDialect> for Dialect {
    fn from(d: CliDialect) -> Self {
        match d {
            CliDialect::Ansi => Dialect::Ansi,
            CliDialect::Datafusion => Dialect::DataFusion,
            CliDialect::Duckdb => Dialect::DuckDb,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CliPipeDialect {
    Databricks,
    Googlesql,
}

impl From<CliPipeDialect> for PipeDialect {
    fn from(d: CliPipeDialect) -> Self {
        match d {
            CliPipeDialect::Databricks => PipeDialect::Databricks,
            CliPipeDialect::Googlesql => PipeDialect::GoogleSql,
        }
    }
}

#[derive(Clone, ValueEnum)]
enum OutputFormat {
    Table,
    Json,
    Csv,
}

#[derive(Subcommand)]
enum Commands {
    /// Validate Pipe SQL syntax and dialect rules without executing (CI / pre-commit friendly).
    Check {
        /// Source pipe SQL dialect to validate against (`databricks` or `googlesql`).
        #[arg(long, value_enum, default_value_t = CliPipeDialect::Databricks)]
        dialect: CliPipeDialect,
        /// Automatically rewrite dialect-incompatible pipe operators (e.g. GoogleSQL -> Databricks).
        #[arg(long)]
        fix: bool,
        /// Inline Pipe SQL query string to validate.
        #[arg(short = 'e', long)]
        expr: Option<String>,
        /// One or more `.sql` files (or `-` for stdin) to validate.
        files: Vec<PathBuf>,
    },
    /// Compile Pipe SQL into standard SQL for a target dialect (reads file, `-e`, `-`, or stdin).
    Compile {
        /// Target standard SQL dialect to emit (`ansi`, `datafusion`, or `duckdb`).
        #[arg(long, value_enum, default_value_t = CliDialect::Datafusion)]
        dialect: CliDialect,
        /// Source pipe SQL dialect to validate against (`databricks` or `googlesql`).
        #[arg(long, value_enum, default_value_t = CliPipeDialect::Databricks)]
        pipe_dialect: CliPipeDialect,
        /// Emit compact single-line SQL instead of multi-line formatted SQL.
        #[arg(long)]
        compact: bool,
        /// Inline Pipe SQL query string to compile.
        #[arg(short = 'e', long)]
        expr: Option<String>,
        /// Input `.sql` file path (or `-` for stdin).
        file: Option<PathBuf>,
    },
    /// Execute Pipe SQL locally against Parquet, CSV, JSON, or Delta Lake tables.
    Run {
        /// Register a local dataset as a table (`NAME=PATH`, repeatable).
        #[arg(long = "table", value_name = "NAME=PATH")]
        tables: Vec<String>,
        /// Source pipe SQL dialect to validate against (`databricks` or `googlesql`).
        #[arg(long, value_enum, default_value_t = CliPipeDialect::Databricks)]
        dialect: CliPipeDialect,
        /// Inline Pipe SQL query string to execute.
        #[arg(short = 'e', long)]
        expr: Option<String>,
        /// Input `.sql` file path (or `-` for stdin).
        file: Option<PathBuf>,
        /// Output rendering format (`table`, `json`, or `csv`).
        #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
        format: OutputFormat,
    },
    /// Format Pipe SQL files deterministically (or stdin with `-`).
    Fmt {
        /// `.sql` files to format (or `-` / stdin).
        files: Vec<PathBuf>,
        /// Exit non-zero (`1`) without modifying files if any input needs formatting.
        #[arg(long)]
        check: bool,
        /// Write formatted SQL to stdout instead of updating files in place.
        #[arg(long)]
        stdout: bool,
    },
    /// Show compiled SQL, pipeline stages, and optional DataFusion query plans.
    Explain {
        /// Register a local dataset as a table to include physical plans (`NAME=PATH`, repeatable).
        #[arg(long = "table", value_name = "NAME=PATH")]
        tables: Vec<String>,
        /// Source pipe SQL dialect to validate against (`databricks` or `googlesql`).
        #[arg(long, value_enum, default_value_t = CliPipeDialect::Databricks)]
        dialect: CliPipeDialect,
        /// Inline Pipe SQL query string to explain.
        #[arg(short = 'e', long)]
        expr: Option<String>,
        /// Input `.sql` file path (or `-` for stdin).
        file: Option<PathBuf>,
    },
    /// Run differential verification fixtures against local DataFusion execution.
    Diff {
        /// Path to differential fixture suite directory.
        #[arg(long)]
        fixtures: PathBuf,
        /// Source pipe SQL dialect (`databricks` or `googlesql`).
        #[arg(long, value_enum, default_value_t = CliPipeDialect::Databricks)]
        dialect: CliPipeDialect,
        /// Emit machine-readable JSON differential report to stdout.
        #[arg(long)]
        json: bool,
        /// Require exact column name ordering to match expected outputs.
        #[arg(long)]
        strict_column_order: bool,
        /// Enforce exact SQL/Arrow column type matches instead of compatible numeric families.
        #[arg(long)]
        strict_types: bool,
        /// Write a Markdown compatibility table to the specified path.
        #[arg(long)]
        markdown_report: Option<PathBuf>,
    },
    /// Start the built-in stdio Language Server Protocol (LSP) server for editors.
    Lsp {
        /// Source pipe SQL dialect (`databricks` or `googlesql`).
        #[arg(long, value_enum, default_value_t = CliPipeDialect::Databricks)]
        dialect: CliPipeDialect,
    },
}

enum CliError {
    Validation(miette::Report),
    UsageOrIo(miette::Report),
}

impl CliError {
    fn exit_code(&self) -> ExitCode {
        match self {
            CliError::Validation(_) => ExitCode::from(1),
            CliError::UsageOrIo(_) => ExitCode::from(2),
        }
    }

    fn report(&self) -> &miette::Report {
        match self {
            CliError::Validation(r) | CliError::UsageOrIo(r) => r,
        }
    }
}

fn read_stdin() -> Result<String, CliError> {
    let mut buf = String::new();
    std::io::stdin()
        .read_to_string(&mut buf)
        .map_err(|e| CliError::UsageOrIo(miette::miette!("failed to read stdin: {e}")))?;
    Ok(buf)
}

fn read_sql_input(expr: Option<String>, file: Option<PathBuf>) -> Result<String, CliError> {
    match (expr, file) {
        (Some(s), _) => Ok(s),
        (None, Some(p)) if p.as_os_str() == "-" => read_stdin(),
        (None, Some(p)) => std::fs::read_to_string(&p).map_err(|e| {
            CliError::UsageOrIo(miette::miette!("failed to read {}: {e}", p.display()))
        }),
        (None, None) => {
            if !std::io::stdin().is_terminal() {
                read_stdin()
            } else {
                Err(CliError::UsageOrIo(miette::miette!(
                    "provide `-e SQL`, a `.sql` file path, or pipe SQL on stdin"
                )))
            }
        }
    }
}

fn parse_table_bindings(raw: &[String]) -> Result<Vec<(String, PathBuf)>, CliError> {
    let mut bindings = Vec::with_capacity(raw.len());
    for item in raw {
        let Some((name, path)) = item.split_once('=') else {
            return Err(CliError::UsageOrIo(miette::miette!(
                "invalid `--table` specification `{item}`; expected `name=path`"
            )));
        };
        if name.trim().is_empty() || path.trim().is_empty() {
            return Err(CliError::UsageOrIo(miette::miette!(
                "invalid `--table` specification `{item}`; name and path must be non-empty"
            )));
        }
        bindings.push((name.trim().to_string(), PathBuf::from(path.trim())));
    }
    Ok(bindings)
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(code) => code,
        Err(err) => {
            eprintln!("{:?}", err.report());
            err.exit_code()
        }
    }
}

async fn run() -> Result<ExitCode, CliError> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Check {
            dialect,
            fix,
            expr,
            files,
        } => {
            let pipe_dialect: PipeDialect = dialect.into();
            if let Some(sql) = expr {
                if fix {
                    let (fixed, _) = rewrite_script(&sql, pipe_dialect)
                        .map_err(|e| CliError::Validation(e.into()))?;
                    check_script(&fixed, pipe_dialect)
                        .map_err(|e| CliError::Validation(e.into()))?;
                    print!("{fixed}");
                } else {
                    check_script(&sql, pipe_dialect).map_err(|e| CliError::Validation(e.into()))?;
                }
                return Ok(ExitCode::SUCCESS);
            }
            let is_stdin_mode =
                files.is_empty() || (files.len() == 1 && files[0].as_os_str() == "-");
            if is_stdin_mode {
                if files.is_empty() && std::io::stdin().is_terminal() {
                    return Err(CliError::UsageOrIo(miette::miette!(
                        "provide `-e SQL`, one or more `.sql` files, or `-` / stdin"
                    )));
                }
                let sql = read_stdin()?;
                if fix {
                    let (fixed, _) = rewrite_script(&sql, pipe_dialect)
                        .map_err(|e| CliError::Validation(e.into()))?;
                    check_script(&fixed, pipe_dialect)
                        .map_err(|e| CliError::Validation(e.into()))?;
                    print!("{fixed}");
                } else {
                    check_script(&sql, pipe_dialect).map_err(|e| CliError::Validation(e.into()))?;
                }
            } else {
                let mut failed = false;
                for file in &files {
                    let sql = std::fs::read_to_string(file).map_err(|e| {
                        CliError::UsageOrIo(miette::miette!(
                            "failed to read {}: {e}",
                            file.display()
                        ))
                    })?;
                    if fix {
                        let outcome = rewrite_script(&sql, pipe_dialect)
                            .map_err(miette::Report::new)
                            .and_then(|(fixed, _)| {
                                check_script(&fixed, pipe_dialect)
                                    .map(|()| fixed)
                                    .map_err(miette::Report::new)
                            });
                        match outcome {
                            Ok(fixed) => {
                                if fixed != sql {
                                    std::fs::write(file, &fixed).map_err(|e| {
                                        CliError::UsageOrIo(miette::miette!(
                                            "failed to write {}: {e}",
                                            file.display()
                                        ))
                                    })?;
                                }
                            }
                            Err(report) => {
                                eprintln!("error in {}:\n{report:?}", file.display());
                                failed = true;
                            }
                        }
                    } else if let Err(err) = check_script(&sql, pipe_dialect) {
                        let report = miette::Report::new(err);
                        eprintln!("error in {}:\n{report:?}", file.display());
                        failed = true;
                    }
                }
                if failed {
                    return Ok(ExitCode::from(1));
                }
            }
        }
        Commands::Compile {
            dialect,
            pipe_dialect,
            compact,
            expr,
            file,
        } => {
            let sql = read_sql_input(expr, file)?;
            let out = compile(
                &sql,
                &CompileOptions {
                    dialect: dialect.into(),
                    source_dialect: pipe_dialect.into(),
                    pretty: !compact,
                },
            )
            .map_err(|e| CliError::Validation(e.into()))?;
            println!("{out}");
        }
        Commands::Run {
            tables,
            dialect,
            expr,
            file,
            format,
        } => {
            let sql = read_sql_input(expr, file)?;
            let bindings = parse_table_bindings(&tables)?;
            let mut engine = LocalEngine::new();
            for (name, path) in bindings {
                engine.register_table(name, path);
            }
            let result = engine
                .execute_with_dialect(&sql, dialect.into())
                .await
                .map_err(|e| CliError::Validation(e.into()))?;
            match format {
                OutputFormat::Table => print!("{}", result.to_table_string()),
                OutputFormat::Json => {
                    let json = result
                        .to_json_string()
                        .map_err(|e| CliError::Validation(e.into()))?;
                    println!("{json}");
                }
                OutputFormat::Csv => print!("{}", result.to_csv_string()),
            }
        }
        Commands::Fmt {
            files,
            check: check_only,
            stdout,
        } => {
            let is_stdin_mode =
                files.is_empty() || (files.len() == 1 && files[0].as_os_str() == "-");
            if is_stdin_mode {
                if files.is_empty() && std::io::stdin().is_terminal() {
                    return Err(CliError::UsageOrIo(miette::miette!(
                        "provide one or more `.sql` files, or `-` / stdin"
                    )));
                }
                let original = read_stdin()?;
                let formatted =
                    format_script(&original).map_err(|e| CliError::Validation(e.into()))?;
                if check_only {
                    if original != formatted {
                        eprintln!("<stdin> is not formatted");
                        return Ok(ExitCode::from(1));
                    }
                } else {
                    print!("{formatted}");
                }
            } else {
                let mut unformatted = Vec::new();
                for file in &files {
                    let original = std::fs::read_to_string(file).map_err(|e| {
                        CliError::UsageOrIo(miette::miette!(
                            "failed to read {}: {e}",
                            file.display()
                        ))
                    })?;
                    let formatted =
                        format_script(&original).map_err(|e| CliError::Validation(e.into()))?;
                    if check_only {
                        if original != formatted {
                            eprintln!("{} is not formatted", file.display());
                            unformatted.push(file.clone());
                        }
                    } else if stdout {
                        print!("{formatted}");
                    } else if original != formatted {
                        std::fs::write(file, &formatted).map_err(|e| {
                            CliError::UsageOrIo(miette::miette!(
                                "failed to write {}: {e}",
                                file.display()
                            ))
                        })?;
                    }
                }
                if !unformatted.is_empty() {
                    return Ok(ExitCode::from(1));
                }
            }
        }
        Commands::Explain {
            tables,
            dialect,
            expr,
            file,
        } => {
            let sql = read_sql_input(expr, file)?;
            let bindings = parse_table_bindings(&tables)?;
            let mut engine = LocalEngine::new();
            for (name, path) in bindings {
                engine.register_table(name, path);
            }
            let explanation = engine
                .explain_with_dialect(&sql, dialect.into())
                .await
                .map_err(|e| CliError::Validation(e.into()))?;
            println!("=== Pipe Stages ({}) ===", explanation.stage_count);
            if explanation.stages.is_empty() {
                println!("(none)");
            } else {
                println!("{}", explanation.stages.join(" -> "));
            }
            println!("\n=== Compiled SQL (DataFusion) ===");
            println!("{}", explanation.compiled_sql);
            if let Some(logical) = explanation.logical_plan {
                println!("\n=== DataFusion Logical Plan ===");
                println!("{logical}");
            }
            if let Some(physical) = explanation.physical_plan {
                println!("\n=== DataFusion Physical Plan ===");
                println!("{physical}");
            }
        }
        Commands::Diff {
            fixtures,
            dialect,
            json,
            strict_column_order,
            strict_types,
            markdown_report,
        } => {
            let report = run_diff_suite_with_options(
                &fixtures,
                &DiffOptions {
                    pipe_dialect: dialect.into(),
                    strict_column_order,
                    check_types: true,
                    strict_types,
                },
            )
            .await
            .map_err(|e| CliError::UsageOrIo(e.into()))?;
            if let Some(md_path) = markdown_report {
                std::fs::write(&md_path, report.to_markdown()).map_err(|e| {
                    CliError::UsageOrIo(miette::miette!(
                        "failed to write {}: {e}",
                        md_path.display()
                    ))
                })?;
            }
            if json {
                let rendered = serde_json::to_string_pretty(&report)
                    .map_err(|e| CliError::Validation(miette::miette!("{e}")))?;
                println!("{rendered}");
            } else {
                for case in &report.cases {
                    if case.passed {
                        println!("PASS  {}", case.name);
                    } else {
                        println!(
                            "FAIL  {}: {}",
                            case.name,
                            case.message.as_deref().unwrap_or("unknown failure")
                        );
                    }
                }
                println!(
                    "\nDifferential Summary: {}/{} passed ({} failed)",
                    report.passed, report.total, report.failed
                );
            }
            if report.failed > 0 || report.total == 0 {
                return Ok(ExitCode::from(1));
            }
        }
        Commands::Lsp { dialect } => {
            let code = lsp::run_stdio_lsp(dialect.into());
            return Ok(if code == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            });
        }
    }
    Ok(ExitCode::SUCCESS)
}
