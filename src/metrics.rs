use crate::campaign::Campaign;
use rust_decimal::Decimal;
use simplecsv::csv::CSVBuilder;

#[derive(Debug, Clone)]
pub struct CampaignMetrics {
    pub id: usize,
    pub symbol: String,
    pub position_size: Decimal,
    pub start: chrono::NaiveDate,
    pub end: Option<chrono::NaiveDate>,
    pub stock_pnl: Decimal,
    pub option_pnl: Decimal,
    pub total_pnl: Decimal,
    pub peak_net_capital: Decimal,
    pub return_on_capital: Option<Decimal>,
    pub option_transaction_count: usize,
    pub status: String,
}

fn stock_pnl(c: &Campaign) -> Decimal {
    c.stock_transactions.iter().map(|t| t.amount + t.fees).sum()
}
fn option_pnl(c: &Campaign) -> Decimal {
    c.option_transactions
        .iter()
        .map(|t| t.amount + t.fees)
        .sum()
}

fn peak_net_capital(c: &Campaign) -> Decimal {
    let mut cash = Decimal::ZERO;
    let mut min_cash = Decimal::ZERO;
    let mut events: Vec<_> = c
        .stock_transactions
        .iter()
        .map(|t| (t.date, t.amount + t.fees))
        .chain(
            c.option_transactions
                .iter()
                .map(|t| (t.date, t.amount + t.fees)),
        )
        .collect();
    events.sort_by_key(|x| x.0);
    for (_, cf) in events {
        cash += cf;
        if cash < min_cash {
            min_cash = cash;
        }
    }
    -min_cash
}

pub fn calculate_campaign_metrics(campaigns: &[Campaign]) -> Vec<CampaignMetrics> {
    let mut cm: Vec<CampaignMetrics> = campaigns
        .iter()
        .map(|c| {
            let sp = stock_pnl(c);
            let op = option_pnl(c);
            let total = sp + op;
            let peak = peak_net_capital(c);

            CampaignMetrics {
                id: c.id,
                symbol: c.symbol.clone(),
                position_size: c.position_size,
                start: c.start,
                end: c.end,
                stock_pnl: sp,
                option_pnl: op,
                total_pnl: total,
                peak_net_capital: peak,
                return_on_capital: (peak.is_zero()).then_some(Decimal::ZERO).or_else(|| {
                    if peak.is_sign_positive() {
                        Some(total / peak)
                    } else {
                        None
                    }
                }),
                option_transaction_count: c.option_transactions.len(),
                status: if c.end.is_some() {
                    "closed".into()
                } else {
                    "open".into()
                },
            }
        })
        .collect();
    // Sort campaigns metrics vector by decreasing start date
    cm.sort_by_key(|c| c.start);
    cm
}

// Summarize the campaign metrics and print to stdout.
pub fn summarize(m: &[CampaignMetrics], sort_annual: String) {
    let closed: Vec<_> = m.iter().filter(|x| x.status == "closed").collect();
    print_campaign_table(m, &sort_annual);
    print_closed_summary(&closed);
}

fn campaign_row(x: &CampaignMetrics) -> (Decimal, String) {
    let return_on_capital = x
        .return_on_capital
        .map_or(Decimal::ZERO, |r| r * Decimal::from(100));
    // Calculate the number of days held, if the campaign is open calculate the days held from start to today
    let days_held = x.end.map_or_else(
        || (chrono::Local::now().date_naive() - x.start).num_days(),
        |e| (e - x.start).num_days(),
    ) as u32;
    let annualized = if days_held > 0 && x.peak_net_capital > Decimal::ZERO {
        x.total_pnl * Decimal::from(365) / x.peak_net_capital / Decimal::from(days_held)
            * Decimal::from(100)
    } else {
        Decimal::ZERO
    };
    let row = format!(
        "{},{},{},{},{},{},${} ({:.2}),${},${} ({:.2}),${},{:.2}%,{:.2}%,{},{}",
        x.id,
        x.symbol,
        x.position_size,
        x.start,
        x.end.map_or("N/A".to_string(), |d| d.to_string()),
        days_held,
        x.stock_pnl,
        x.stock_pnl / x.position_size,
        x.option_pnl,
        x.total_pnl,
        x.total_pnl / x.position_size,
        x.peak_net_capital,
        return_on_capital,
        annualized,
        x.option_transaction_count,
        x.status
    );
    (annualized, row)
}

fn print_campaign_table(metrics: &[CampaignMetrics], sort_annual: &str) {
    let mut entries: Vec<_> = metrics.iter().map(campaign_row).collect();
    if sort_annual.to_lowercase().starts_with('a') {
        entries.sort_by_key(|entry| entry.0);
    } else if sort_annual.to_lowercase().starts_with('d') {
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    }
    let rows = entries.into_iter().map(|(_, row)| row).collect();
    let csv_builder = CSVBuilder::new().has_header(true).header(
        "ID,Symbol,Size,Start,End,Days,StockPL,OptionPL,TotalPL,PeakNetCapital,ReturnOnCapital,Annualized,OptionTxns,Status".to_string(),
    );
    csv_builder.rows(rows).build().pretty_print();
}

struct ClosedSummary {
    wins: usize,
    losses: usize,
    win_rate: String,
    avg_win: Decimal,
    avg_loss: Decimal,
    stock_pnl: Decimal,
    option_pnl: Decimal,
    pnl: Decimal,
    payoff_ratio: Decimal,
    profit_factor: Decimal,
    net_capital: Decimal,
    avg_roc: String,
    total_days_held: i64,
}

fn calculate_win_loss_totals(campaigns: &[&CampaignMetrics]) -> (usize, usize, Decimal, Decimal) {
    let win_total = campaigns
        .iter()
        .filter(|x| x.total_pnl > Decimal::ZERO)
        .map(|x| x.total_pnl)
        .sum::<Decimal>();
    let wins = campaigns
        .iter()
        .filter(|x| x.total_pnl > Decimal::ZERO)
        .count();
    let loss_total = campaigns
        .iter()
        .filter(|x| x.total_pnl < Decimal::ZERO)
        .map(|x| x.total_pnl)
        .sum::<Decimal>();
    let losses = campaigns
        .iter()
        .filter(|x| x.total_pnl < Decimal::ZERO)
        .count();
    (wins, losses, win_total, loss_total)
}

fn calculate_win_rate(wins: usize, total: usize) -> String {
    if total == 0 {
        format!("{:.2}%", Decimal::ZERO)
    } else {
        format!(
            "{:.2}%",
            Decimal::from(wins as i64) / Decimal::from(total as i64) * Decimal::from(100)
        )
    }
}

fn calculate_avg_roc(campaigns: &[&CampaignMetrics], net_capital: Decimal) -> String {
    let value = if net_capital > Decimal::ZERO && !campaigns.is_empty() {
        campaigns
            .iter()
            .filter_map(|x| x.return_on_capital)
            .sum::<Decimal>()
            / Decimal::from(campaigns.len() as i64)
            * Decimal::from(100)
    } else {
        Decimal::ZERO
    };
    format!("{:.2}%", value)
}

fn calculate_closed_summary(campaigns: &[&CampaignMetrics]) -> ClosedSummary {
    let (wins, losses, win_total, loss_total) = calculate_win_loss_totals(campaigns);
    let avg_win = if wins > 0 {
        win_total / Decimal::from(wins as i64)
    } else {
        Decimal::ZERO
    };
    let avg_loss = if losses > 0 {
        loss_total / Decimal::from(losses as i64)
    } else {
        Decimal::ZERO
    };
    let win_rate = calculate_win_rate(wins, campaigns.len());
    let payoff_ratio = if -avg_loss > Decimal::ZERO {
        avg_win / -avg_loss
    } else {
        Decimal::ZERO
    };
    let gross_profit = win_total;
    let gross_loss = campaigns
        .iter()
        .filter(|x| x.total_pnl < Decimal::ZERO)
        .map(|x| x.total_pnl.abs())
        .sum::<Decimal>();
    let profit_factor = if gross_loss > Decimal::ZERO {
        gross_profit / gross_loss
    } else {
        Decimal::ZERO
    };
    let net_capital = campaigns
        .iter()
        .map(|x| x.peak_net_capital)
        .sum::<Decimal>();
    let avg_roc = calculate_avg_roc(campaigns, net_capital);
    let pnl = campaigns.iter().map(|x| x.total_pnl).sum();
    let total_days_held = campaigns
        .iter()
        .filter_map(|x| x.end.map(|end| (end - x.start).num_days()))
        .sum();

    ClosedSummary {
        wins,
        losses,
        win_rate,
        avg_win,
        avg_loss,
        stock_pnl: campaigns.iter().map(|x| x.stock_pnl).sum(),
        option_pnl: campaigns.iter().map(|x| x.option_pnl).sum(),
        pnl,
        payoff_ratio,
        profit_factor,
        net_capital,
        avg_roc,
        total_days_held,
    }
}

fn print_closed_summary(campaigns: &[&CampaignMetrics]) {
    let summary = calculate_closed_summary(campaigns);
    let csv_builder = CSVBuilder::new().has_header(true).header(
        "Total,Win,Loss,WinRate,AvgWinPL,AvgLossPL,StockPL,OptionPL,CampaignPL,PayoffRatio,ProfitFactor,NetCapital,AvgROC,DaysHeld".to_string(),
    );
    csv_builder
        .row(format!(
            "{},{},{},{},${:.2},${:.2},${:.2},${:.2},${:.2},{:.2},{:.2},${:.2},{},{}",
            campaigns.len(),
            summary.wins,
            summary.losses,
            summary.win_rate,
            summary.avg_win,
            summary.avg_loss,
            summary.stock_pnl,
            summary.option_pnl,
            summary.pnl,
            summary.payoff_ratio,
            summary.profit_factor,
            summary.net_capital,
            summary.avg_roc,
            summary.total_days_held,
        ))
        .build()
        .pretty_print();
}
