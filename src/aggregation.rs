use std::collections::HashMap;

use chrono::Datelike;
use rust_decimal::Decimal;
use simplecsv::csv::CSVBuilder;

use crate::transaction::Transaction;

#[derive(Debug, Clone)]
pub struct Totals {
    buy_to_close: Decimal,
    sell_to_open: Decimal,
    buy: Decimal,
    sell: Decimal,
    net_option: Decimal,
    net_stock: Decimal,
    net_trading: Decimal,
    net_investment: Decimal,
    deposit_total: Decimal,
    withdrawal_total: Decimal,
}

#[derive(Debug, Clone)]
pub struct PositionTotals {
    option_total: Decimal,
    stock_total: Decimal,
    all_total: Decimal,
}

impl Default for Totals {
    fn default() -> Self {
        Self::new()
    }
}

impl Totals {
    pub fn new() -> Self {
        Totals {
            buy_to_close: Decimal::from(0),
            sell_to_open: Decimal::from(0),
            buy: Decimal::from(0),
            sell: Decimal::from(0),
            net_option: Decimal::from(0),
            net_stock: Decimal::from(0),
            net_trading: Decimal::from(0),
            net_investment: Decimal::from(0),
            withdrawal_total: Decimal::from(0),
            deposit_total: Decimal::from(0),
        }
    }
}

impl Default for PositionTotals {
    fn default() -> Self {
        Self::new()
    }
}

impl PositionTotals {
    pub fn new() -> Self {
        PositionTotals {
            option_total: Decimal::from(0),
            stock_total: Decimal::from(0),
            all_total: Decimal::from(0),
        }
    }
}

pub fn aggregate_monthly_transactions(transactions: &[Transaction]) -> HashMap<(i32, u32), Totals> {
    aggregate_transactions(transactions, true)
}

pub fn aggregate_yearly_transactions(transactions: &[Transaction]) -> HashMap<(i32, u32), Totals> {
    aggregate_transactions(transactions, false)
}

fn aggregate_transactions(
    transactions: &[Transaction],
    monthly: bool,
) -> HashMap<(i32, u32), Totals> {
    let mut totals: HashMap<(i32, u32), Totals> = HashMap::new();
    for transaction in transactions {
        let year = transaction.date.year();
        let mut month = 0;
        if monthly {
            month = transaction.date.month();
        }
        let key = (year, month);
        let entry = totals.entry(key).or_default();
        match transaction.action.as_str() {
            "Buy to Close" => entry.buy_to_close += transaction.amount,
            "Sell to Open" => entry.sell_to_open += transaction.amount,
            "Buy" => entry.buy += transaction.amount,
            "Sell" => entry.sell += transaction.amount,
            "Journal" => {
                let trans_descr = transaction.description.to_lowercase();
                if trans_descr.contains("transfer funds from") {
                    entry.deposit_total += transaction.amount;
                } else if trans_descr.contains("transfer funds to") {
                    entry.withdrawal_total += transaction.amount;
                }
            }
            "MoneyLink Transfer" => entry.deposit_total += transaction.amount,
            _ => {}
        }

        match transaction.action.as_str() {
            "Buy to Close" | "Sell to Open" => entry.net_option += transaction.amount,
            "Buy" | "Sell" => entry.net_stock += transaction.amount,
            _ => {}
        }
        entry.net_trading = entry.net_option + entry.net_stock;
        entry.net_investment = entry.buy.abs() - entry.sell.abs() + entry.sell_to_open.abs()
            - entry.buy_to_close.abs();
    }

    totals
}

pub fn aggregate_position_totals(transactions: &[Transaction]) -> HashMap<String, PositionTotals> {
    let mut position_totals: HashMap<String, PositionTotals> = HashMap::new();
    for transaction in transactions {
        let position_key = transaction.symbol.clone();
        let entry = position_totals.entry(position_key).or_default();
        match transaction.action.as_str() {
            "Buy to Close" | "Sell to Open" => entry.option_total += transaction.amount,
            "Buy" | "Sell" => entry.stock_total += transaction.amount,
            _ => {}
        }
        entry.all_total = entry.option_total + entry.stock_total;
    }
    position_totals
}

pub fn summarize_totals(totals: &HashMap<(i32, u32), Totals>) {
    let csv_builder = CSVBuilder::new();
    let header_string = "Year,Month,OptionPremium,OptionBuyback,OptionRatio,StockBuy,StockSell,StockNet,OptionNet,NetTrading,NetInvestment,NetCashInFlow,NetCashOutFlow";
    let csv_builder = csv_builder
        .has_header(true)
        .header(header_string.to_string());

    let mut sorted_totals: Vec<_> = totals.iter().collect();
    sorted_totals.sort_by_key(|(key, _)| *key);

    let mut rows: Vec<String> = sorted_totals
        .iter()
        .map(|((year, month), totals)| format_summary_row(&year.to_string(), &month.to_string(), totals))
        .collect();
    rows.push(String::new());

    let grand_totals = sum_totals(sorted_totals.iter().map(|entry| entry.1));
    rows.push(format_summary_row("Totals", "", &grand_totals));

    csv_builder.rows(rows).build().pretty_print();
}

fn format_summary_row(year: &str, month: &str, totals: &Totals) -> String {
    let option_ratio = if totals.buy_to_close.is_zero() {
        Decimal::from(0)
    } else {
        totals.sell_to_open / totals.buy_to_close.abs()
    };

    format!(
        "{},{},${},${},{:.2},${},${},${},${},${},${},${},${}",
        year,
        month,
        totals.sell_to_open,
        totals.buy_to_close,
        option_ratio,
        totals.buy,
        totals.sell,
        totals.net_stock,
        totals.net_option,
        totals.net_trading,
        totals.net_investment,
        totals.deposit_total,
        totals.withdrawal_total
    )
}

fn sum_totals<'a>(totals: impl Iterator<Item = &'a Totals>) -> Totals {
    let mut sum = Totals::new();
    for totals in totals {
        sum.buy_to_close += totals.buy_to_close;
        sum.sell_to_open += totals.sell_to_open;
        sum.buy += totals.buy;
        sum.sell += totals.sell;
        sum.net_option += totals.net_option;
        sum.net_stock += totals.net_stock;
        sum.net_trading += totals.net_trading;
        sum.net_investment += totals.net_investment;
        sum.deposit_total += totals.deposit_total;
        sum.withdrawal_total += totals.withdrawal_total;
    }
    sum
}
