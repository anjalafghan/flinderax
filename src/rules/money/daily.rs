//! One read of the settled plan. Spending over an allowance and cash missing for the
//! same purchase are different views of the purchase. Never add them together.
use super::{Plan, PlanInput, cash::HeldKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct DailyCheck {
    pub personal_over_paise: i64,
    pub dates_over_paise: i64,
    // Still to set aside, after existing bill cover.
    pub cards_paise: i64,
    // Available across the spending pool after keeping other commitments and Dates.
    pub ready_paise: i64,
    pub card_gap_paise: i64,
    pub other_gap_paise: i64,
    pub offer: Option<ReserveOffer>,
}

/// Reviewed against a fresh plan in the write transaction. One bill at a time so
/// a partial cover has one clear destination and a single undo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct ReserveOffer {
    pub period: String,
    pub key: String,
    pub card: String,
    pub account_id: String,
    pub reserve: String,
    pub open_paise: i64,
    pub gap_paise: i64,
    pub max_paise: i64,
}

pub(super) fn check(input: &PlanInput, p: &Plan) -> Option<DailyCheck> {
    let dates_over = p.spending.dates.map_or(0, |d| d.left_paise.saturating_neg().max(0));
    let personal_over = p.spending.overspend_paise.saturating_sub(dates_over);
    // Dates money that couldn't be kept is outside cash.free. Don't quietly
    // offer it for a transfer. A missed voluntary savings target isn't a bill.
    let short = p
        .in_hand
        .short_paise
        .saturating_add(p.pots.dates.as_ref().map_or(0, |d| d.held_back_paise));
    if short == 0 && personal_over == 0 && dates_over == 0 {
        return None;
    }
    let cards = p.in_hand.held.iter().find(|h| h.kind == HeldKind::Cards).map_or(0, |h| h.paise);
    let gap = short.min(cards);
    Some(DailyCheck {
        personal_over_paise: personal_over,
        dates_over_paise: dates_over,
        cards_paise: cards,
        ready_paise: cards - gap,
        card_gap_paise: gap,
        other_gap_paise: short - gap,
        offer: offer(input, p, gap),
    })
}

fn offer(input: &PlanInput, p: &Plan, gap: i64) -> Option<ReserveOffer> {
    if gap <= 0
        || p.spare.kept_paise <= 0
        || p.actions.iter().any(|a| a.ledger.as_ref().is_some_and(|l| l.kind == "take_back"))
    {
        return None;
    }
    let home = p.pots.savings.account_id.as_ref()?;
    let reserve = input.accounts.iter().find(|a| &a.id == home && !a.locked && !a.dates_purpose)?;
    let account = p.accounts.iter().find(|a| &a.account_id == home && a.gap.is_none())?;
    let (ledger, card) = p
        .actions
        .iter()
        .filter_map(|a| a.ledger.as_ref())
        .filter(|l| l.kind == "card_bill" && l.to_account_id.as_ref() == Some(home))
        .filter_map(|l| {
            let (id, _) = l.key.split_once(':')?;
            let c = p.cards.iter().find(|c| c.card_id == id)?;
            // Two bills without distinct dates share a key and can't be targeted separately.
            if c.due_date == c.next_due_date && c.due_now_paise > 0 && c.next_bill_est_paise > 0 {
                return None;
            }
            Some((l, c))
        })
        .min_by_key(|(l, _)| l.key.split_once(':').map(|(_, date)| date))?;
    let open = ledger.parts.first().map_or(ledger.amount_paise, |part| part.amount_paise);
    let max = gap.min(open).min(p.spare.kept_paise).min(account.free.paise);
    (max > 0).then(|| ReserveOffer {
        period: p.period.start.to_string(),
        key: ledger.key.clone(),
        card: card.name.clone(),
        account_id: home.clone(),
        reserve: reserve.name.clone(),
        open_paise: open,
        gap_paise: gap,
        max_paise: max,
    })
}

#[cfg(test)]
mod tests {
    use crate::rules::money::{input::*, plan, test_fixtures::*};

    fn household(spent: i64) -> PlanInput {
        let mut i = fixture();
        i.accounts[0].balance = 50_000;
        i.accounts[1].balance = 250_000;
        i.settings.spending = Some(50_000);
        i.settings.savings_floor = Some(100_000);
        i.incomes[0].amount = 50_000;
        i.incomes[0].day = 1;
        i.commitments.clear();
        i.cards = vec![card("card", "Everyday", spent)];
        i.cards[0].tracked_since = None;
        i.cards[0].spent_this_period = Some(spent);
        i
    }

    #[test]
    fn overspend_is_one_gap_even_when_another_card_has_no_data() {
        let mut i = household(200_000);
        let mut missing = card("other", "Unknown", 0);
        missing.spent_this_period = None;
        i.cards.push(missing);
        let p = plan(&i);
        let d = p.daily.unwrap();
        assert_eq!((d.personal_over_paise, d.card_gap_paise, d.other_gap_paise), (150_000, 150_000, 0));
        assert_eq!((d.cards_paise, d.ready_paise), (200_000, 50_000));
        assert_eq!(d.offer.unwrap().max_paise, 150_000);
        assert_eq!((p.safe_to_spend.paise, p.per_week.paise, p.pots.myself.per_day_paise), (0, 0, 0));
        // A partial recovery can leave less than the spare-plan notification threshold.
        i.accounts[1].balance = 110_000;
        assert_eq!(plan(&i).daily.unwrap().offer.unwrap().max_paise, 10_000);
        i.accounts[1].balance = 100_000;
        assert!(plan(&i).daily.unwrap().offer.is_none());
    }

    #[test]
    fn allowance_cash_and_dates_are_independent() {
        let mut i = household(200_000);
        i.accounts[0].balance = 300_000;
        let d = plan(&i).daily.unwrap();
        assert_eq!((d.personal_over_paise, d.card_gap_paise), (150_000, 0));
        i.cards[0].spent_this_period = Some(0);
        i.accounts[0].balance = 50_000;
        let d = plan(&i).daily.unwrap();
        assert_eq!((d.personal_over_paise, d.card_gap_paise), (0, 150_000));
        let mut normal = household(20_000);
        assert!(plan(&normal).daily.is_none());
        assert_eq!(plan(&normal).safe_to_spend.paise, 30_000);
        normal.dates = Some(DatesIn { own_paid: 20_000,
            carry: 0,
            budget: 10_000,
            partner_covers: 0,
            spent: 20_000,
        });
        let d = plan(&normal).daily.unwrap();
        assert_eq!((d.dates_over_paise, d.personal_over_paise), (10_000, 0));
        normal.dates = None;
        assert!(plan(&normal).daily.is_none());
    }
}
