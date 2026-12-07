use std::collections::HashSet;

use anyhow::{Context, Result};
use campaignanalyzer::{aggregation, campaign, metrics, parser};
use chrono::NaiveDate;
use clap::Parser;

#[derive(Parser, Debug)]
#[command(version, about)]
struct Args {
    // Stock symbol
    #[arg(short, long, default_value_t = String::from("ALLSTOCKS"))]
    stock: String,
    // Start Date
    #[arg(short, long, default_value_t = String::from("2020-01-01"))]
    date: String,
    // Sort by returns
    #[arg(short, long, default_value_t = String::from("N"))]
    ret: String,
    // Filter by open / closed campaigns
    #[arg(short,long,default_value_t = String::from("A"))]
    camp_status: String,
    // Print Transactions
    #[arg(short, long, default_value_t = false)]
    transaction: bool,
}

const TRANSACTION_INPUT: &str = "/home/leher/Documents/stocks/brokerage-transactions-all.csv";

fn main() -> Result<()> {
    // read env arg with -s	flag
    let args = Args::parse();
    let start_date = parsestart_date(&args)?;
    let sort_annual = args.ret.clone();

    println!(
        "Starting analysis with stock: {}, date: {}.",
        args.stock, args.date
    );

    let mut transactions = parser::read_transactions(TRANSACTION_INPUT)?;
    println!("Loaded {} transactions.", transactions.len());

    filter_transactions(&args, start_date, &mut transactions);

    // Build and  attach options to campaigns
    let mut campaigns = campaign::build_campaigns(&transactions);
    campaign::attach_options(&mut campaigns, &transactions);

    let mut campaign_metrics = metrics::calculate_campaign_metrics(&campaigns);
    filter_campaign_status(&args, &mut transactions, &mut campaign_metrics);

    print_transactions(args, &transactions);

    metrics::summarize(&campaign_metrics, sort_annual);

    let monthly_totals = aggregation::aggregate_monthly_transactions(&transactions);
    aggregation::summarize_totals(&monthly_totals);

    let yearly_totals = aggregation::aggregate_yearly_transactions(&transactions);
    aggregation::summarize_totals(&yearly_totals);

    Ok(())
}

fn filter_transactions(
    args: &Args,
    start_date: NaiveDate,
    transactions: &mut Vec<campaignanalyzer::transaction::Transaction>,
) {
    // Precompute the match all symbols flag
    let is_all_stocks = args.stock.eq_ignore_ascii_case("ALLSTOCKS");

    // Filter transactions by stock symbol if provided
    transactions.retain(|t| {
        t.date > start_date
            && (is_all_stocks
                || t.get_ticker()
                    .is_some_and(|w| w.eq_ignore_ascii_case(&args.stock)))
    });

    if !is_all_stocks {
        println!(
            "Filtered to {} transactions for symbol {} and date {}.",
            transactions.len(),
            args.stock,
            start_date
        );
    }
}

fn filter_campaign_status(
    args: &Args,
    transactions: &mut Vec<campaignanalyzer::transaction::Transaction>,
    campaign_metrics: &mut Vec<metrics::CampaignMetrics>,
) {
    let status_prefix = match args.camp_status.as_bytes().first().copied() {
        Some(b'O' | b'o') => Some("open"),
        Some(b'C' | b'c') => Some("closed"),
        _ => None,
    };

    if let Some(prefix) = status_prefix {
        campaign_metrics.retain(|c| {
            c.status
                .get(..prefix.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
        });

        let symbols: HashSet<&str> = campaign_metrics.iter().map(|c| c.symbol.as_str()).collect();

        transactions.retain(|t| {
            t.get_ticker()
                .is_some_and(|w| symbols.contains(w.to_uppercase().as_str()))
        });

        println!(
            "Filtered to {} transactions over {} symbols",
            transactions.len(),
            symbols.len()
        );
    }
}

fn print_transactions(args: Args, transactions: &Vec<campaignanalyzer::transaction::Transaction>) {
    if args.transaction {
        println!();
        for t in transactions {
            println!("{}", t.pretty_print());
        }
    }
}

fn parsestart_date(args: &Args) -> std::prelude::v1::Result<NaiveDate, anyhow::Error> {
    NaiveDate::parse_from_str(&args.date, "%Y-%m-%d")
        .with_context(|| format!("invalid --date: {} ", args.date))
}
