//! An account's kind, role and purpose, read in one place (`accounts.kind`, `role`, `locked`,
//! `purpose`). Rule code carries these enums, never the stored strings; SQL spells the stored
//! strings only through [`sql`].

use serde::Serialize;

/// What the account is (`accounts.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bank,
    Fd,
    Rd,
    Cash,
    /// Money kept with a payee to spend there (a railway wallet): its texts name it, not digits;
    /// what it pays out is spending, what comes in is a top-up of your own money.
    Wallet,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Bank, Kind::Fd, Kind::Rd, Kind::Cash, Kind::Wallet];

    /// The stored kind; `None` for anything else.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Bank => "bank",
            Kind::Fd => "fd",
            Kind::Rd => "rd",
            Kind::Cash => "cash",
            Kind::Wallet => "wallet",
        }
    }
}

/// What the account does in the plan (`accounts.role`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Spending,
    Reserve,
    Other,
}

impl Role {
    pub const ALL: [Role; 3] = [Role::Spending, Role::Reserve, Role::Other];

    /// The stored role; anything else is `Other`.
    pub fn parse(s: &str) -> Self {
        match s {
            "spending" => Self::Spending,
            "reserve" => Self::Reserve,
            _ => Self::Other,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Spending => "spending",
            Role::Reserve => "reserve",
            Role::Other => "other",
        }
    }
}

/// One account, as its columns say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Account {
    pub kind: Kind,
    pub role: Role,
    pub locked: bool,
    /// Kept for Dates (`purpose = 'dates'`, a trips RD).
    pub dates: bool,
}

impl Account {
    /// The one door from the stored columns. An unknown kind reads as a bank account (the schema's
    /// CHECK allows none).
    pub fn from_columns(kind: &str, role: &str, locked: bool, purpose: Option<&str>) -> Self {
        Account { kind: Kind::parse(kind).unwrap_or(Kind::Bank), role: Role::parse(role), locked, dates: purpose == Some("dates") }
    }

    /// The side of money moved between the spending account and the reserve this account is on:
    /// its role while unlocked; a locked account is never either (a fixed deposit is no reserve).
    pub fn side(&self) -> Role {
        if self.locked { Role::Other } else { self.role }
    }

    /// The spending account or the reserve (unlocked): half of a transfer between them.
    pub fn is_transfer_side(&self) -> bool {
        self.side() != Role::Other
    }

    /// Its debits are spending, counted against the allowance: the spending account's, and an
    /// unlocked wallet's, and an unlocked cash wallet's unless it is the reserve (a cash wallet keeps
    /// the default `Other` role: an ATM withdrawal into it is filed `transfer`, so what is paid from
    /// it must count here, or cash spending would never reach the allowance; a reserve one is already
    /// in `Accounts.reserve` and would be counted twice).
    pub fn counts_spending(&self) -> bool {
        self.side() == Role::Spending
            || (self.kind == Kind::Wallet && !self.locked)
            || (self.kind == Kind::Cash && !self.locked && self.role != Role::Reserve)
    }

    /// Payments are typed into it by hand (a cash wallet); a bank's arrive by text or statement.
    pub fn takes_manual_entries(&self) -> bool {
        self.kind == Kind::Cash
    }

    /// Kept for Dates: payments into it come out of the Dates pot, not savings.
    pub fn is_dates_pot(&self) -> bool {
        self.dates
    }
}

/// The stored strings, quoted for SQL: the one place a query spells a role, kind or purpose.
/// Queries splice them in with `format!` (constants only, so `AssertSqlSafe` holds).
pub mod sql {
    pub const SPENDING: &str = "'spending'";
    pub const RESERVE: &str = "'reserve'";
    pub const CASH: &str = "'cash'";
    pub const DATES: &str = "'dates'";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_roles_read_and_write_their_stored_strings() {
        for k in Kind::ALL {
            assert_eq!(Kind::parse(k.as_str()), Some(k));
        }
        assert_eq!(Kind::parse("bank"), Some(Kind::Bank));
        assert_eq!(Kind::parse("cash"), Some(Kind::Cash));
        assert_eq!(Kind::parse("savings"), None);
        for r in Role::ALL {
            assert_eq!(Role::parse(r.as_str()), r);
        }
        assert_eq!(Role::parse("reserve"), Role::Reserve);
        assert_eq!(Role::parse("nonsense"), Role::Other);
    }

    #[test]
    fn the_sql_spellings_are_the_stored_strings() {
        assert_eq!(sql::SPENDING, format!("'{}'", Role::Spending.as_str()));
        assert_eq!(sql::RESERVE, format!("'{}'", Role::Reserve.as_str()));
        assert_eq!(sql::CASH, format!("'{}'", Kind::Cash.as_str()));
        assert_eq!(sql::DATES, "'dates'");
    }

    #[test]
    fn the_door_answers_what_the_code_asks() {
        let hdfc = Account::from_columns("bank", "spending", false, None);
        assert_eq!((hdfc.side(), hdfc.is_transfer_side(), hdfc.counts_spending()), (Role::Spending, true, true));
        let kotak = Account::from_columns("bank", "reserve", false, None);
        assert_eq!((kotak.side(), kotak.is_transfer_side(), kotak.counts_spending()), (Role::Reserve, true, false));
        // A locked account is on no side, whatever its role says.
        let locked = Account::from_columns("bank", "reserve", true, None);
        assert_eq!((locked.side(), locked.is_transfer_side(), locked.role), (Role::Other, false, Role::Reserve));
        let locked_spending = Account::from_columns("bank", "spending", true, None);
        assert!(!locked_spending.counts_spending());
        let rd = Account::from_columns("rd", "other", true, Some("dates"));
        assert_eq!((rd.kind, rd.is_dates_pot(), rd.is_transfer_side()), (Kind::Rd, true, false));
        assert!(!Account::from_columns("fd", "other", true, None).is_dates_pot());
        assert!(Account::from_columns("cash", "other", false, None).takes_manual_entries());
        assert!(!hdfc.takes_manual_entries());
        assert_eq!(Account::from_columns("odd", "other", false, None).kind, Kind::Bank);
    }

    #[test]
    fn a_wallet_spends_but_is_never_half_of_a_transfer() {
        let wallet = Account::from_columns("wallet", "other", false, None);
        assert_eq!(wallet.kind, Kind::Wallet);
        assert!(wallet.counts_spending());
        assert!(!wallet.is_transfer_side());
        assert_eq!(wallet.side(), Role::Other);
        assert!(!wallet.takes_manual_entries());
        assert!(!Account::from_columns("wallet", "other", true, None).counts_spending(), "a locked wallet is not spent from");
    }

    #[test]
    fn a_cash_wallet_counts_its_spending_unless_it_is_the_reserve() {
        // Simplify review, "possible money bug": a cash wallet keeps the default role `other`, and
        // the ATM cash moved into it is a transfer, so its own debits are the spending.
        for role in ["other", "spending"] {
            let cash = Account::from_columns("cash", role, false, None);
            assert!(cash.counts_spending(), "{role}");
        }
        // Review fix: a cash account with role reserve already sits in `Accounts.reserve`; counting
        // its debits as spending too would count it twice.
        let reserve_cash = Account::from_columns("cash", "reserve", false, None);
        assert!(!reserve_cash.counts_spending(), "a reserve cash account is the reserve, not spending");
        let cash = Account::from_columns("cash", "other", false, None);
        assert!(!cash.is_transfer_side(), "never half of a transfer");
        assert!(!Account::from_columns("cash", "other", true, None).counts_spending(), "a locked cash wallet is not spent from");
    }
}
