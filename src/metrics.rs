use crate::campaign::Campaign;
use rust_decimal::Decimal;
use simplecsv::csv::CSVBuilder;

#[derive(Debug, Clone)]
pub struct CampaignMetrics {
    pub id: usize,
    pub symbol: String,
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

pub fn summarize(m: &[CampaignMetrics], sort_annual: String) {
    let c: Vec<_> = m.iter().filter(|x| x.status == "closed").collect();
    let win_total: Decimal = c
        .iter()
        .filter(|x| x.total_pnl > Decimal::ZERO)
        .map(|x| x.total_pnl)
        .sum();
    let wins = c.iter().filter(|x| x.total_pnl > Decimal::ZERO).count();
    let loss_total: Decimal = c
        .iter()
        .filter(|x| x.total_pnl < Decimal::ZERO)
        .map(|x| x.total_pnl)
        .sum();
    let losses = c.iter().filter(|x| x.total_pnl < Decimal::ZERO).count();
    let pnl: Decimal = c.iter().map(|x| x.total_pnl).sum();
    let gp: Decimal = c
        .iter()
        .filter(|x| x.total_pnl > Decimal::ZERO)
        .map(|x| x.total_pnl)
        .sum();
    let gl: Decimal = c
        .iter()
        .filter(|x| x.total_pnl < Decimal::ZERO)
        .map(|x| x.total_pnl.abs())
        .sum();

    let mut entries: Vec<(Decimal, String)> = Vec::with_capacity(m.len());
    for x in m {
        let return_on_capital = x
            .return_on_capital
            .map_or(Decimal::ZERO, |r| r * Decimal::from(100));
        // Number of days the stock has held (end - start)
        let days_held = x.end.map_or(0, |e| (e - x.start).num_days()) as u32;
        // Calculate simple annualized returns
        let returns_annualized = if days_held > 0 && x.peak_net_capital > Decimal::ZERO {
            x.total_pnl * Decimal::from(365) / x.peak_net_capital / Decimal::from(days_held)
                * Decimal::from(100)
        } else {
            Decimal::ZERO
        };
        let row = format!(
            "{},{},{},{},${},${},${},${},{:.2}%,{:.2}%,{},{}",
            x.id,
            x.symbol,
            x.start,
            x.end.map_or("N/A".to_string(), |d| d.to_string()),
            x.stock_pnl,
            x.option_pnl,
            x.total_pnl,
            x.peak_net_capital,
            return_on_capital,
            returns_annualized,
            x.option_transaction_count,
            x.status
        );
        entries.push((returns_annualized, row));
    }

    if sort_annual.to_lowercase().starts_with('a') {
        entries.sort_by_key(|a| a.0);
    } else if sort_annual.to_lowercase().starts_with('d') {
        entries.sort_by_key(|a| std::cmp::Reverse(a.0));
    }

    let rows = entries.into_iter().map(|(_, row)| row).collect();

    let csv_builder = CSVBuilder::new();
    let csv_builder = csv_builder.has_header(true).header("ID,Symbol,Start,End,StockPL,OptionPL,TotalPL,PeakNetCapital,ReturnOnCapital,Annualized,OptionTxns,Status".to_string());
    let csv_file = csv_builder.rows(rows).build();
    csv_file.pretty_print();

    // Calculate campaign profit per day for each campaign and print the average
    let mut total_days_held = 0;
    c.iter().filter(|x| x.end.is_some()).for_each(|x| {
        total_days_held += (x.end.unwrap() - x.start).num_days();
    });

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
    let win_rate = if !c.is_empty() {
        format!(
            "{:.2}%",
            Decimal::from(wins as i64) / Decimal::from(c.len() as i64) * Decimal::from(100)
        )
    } else {
        format!("{:.2}%", Decimal::ZERO)
    };
    let stock_pnl_sum = c.iter().map(|x| x.stock_pnl).sum::<Decimal>();
    let option_pnl_sum = c.iter().map(|x| x.option_pnl).sum::<Decimal>();
    let payoff_ratio = if -avg_loss > Decimal::ZERO {
        avg_win / -avg_loss
    } else {
        Decimal::ZERO
    };
    let profit_factor = if gl > Decimal::ZERO {
        gp / gl
    } else {
        Decimal::ZERO
    };

    let net_capital = c.iter().map(|x| x.peak_net_capital).sum::<Decimal>();
    let avg_roc = if (c.iter().map(|x| x.peak_net_capital).sum::<Decimal>()) > Decimal::ZERO {
        let temp = c
            .iter()
            .filter_map(|x| x.return_on_capital)
            .sum::<Decimal>()
            / Decimal::from(c.len() as i64)
            * Decimal::from(100);
        format!("{:.2}%", temp)
    } else {
        format!("{:.2}%", Decimal::ZERO)
    };

    let csv_builder = CSVBuilder::new();
    let csv_builder = csv_builder.has_header(true).header("Total,Win,Loss,WinRate,AvgWinPL,AvgLossPL,StockPL,OptionPL,CampaignPL,PayoffRatio,ProfitFactor,NetCapital,AvgROC,DaysHeld".to_string());

    csv_builder
        .row(format!(
            "{},{},{},{},${:.2},${:.2},${:.2},${:.2},${:.2},{:.2},{:.2},${:.2},{},{}",
            c.len(),
            wins,
            losses,
            win_rate,
            avg_win,
            avg_loss,
            stock_pnl_sum,
            option_pnl_sum,
            pnl,
            payoff_ratio,
            profit_factor,
            net_capital,
            avg_roc,
            total_days_held,
        ))
        .build()
        .pretty_print();
}
