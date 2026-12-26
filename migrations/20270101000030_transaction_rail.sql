-- Simplify review 1.2: each structural fact about a bank row is decided once, at ingest
-- (`rules::classify`), and kept on the row, so money code never reads `raw_text` again.
--
-- `rail` (NULL: none), decided by these rules in this order, the first that holds:
--   'atm'      a debit whose text says cash came out of an ATM;
--   'interest' the text says INTEREST;
--   'cred'     a credit whose payee or text ends "PAID VIA CRE(D)" (a card bill through CRED);
--   'self'     the text names the payee as SELF (a whole word).
--
-- Only a column is added and filled: no table is rebuilt. New rows get it from `rules::classify`
-- (`rail_of`); the fill below spells the same rules in SQL for the rows already stored. The ATM
-- wording is a regex there, matched here by its parts without the distance limits; they agree on
-- every row of the production copy of 16 Dec 2026 and on every parser fixture
-- (`rules::classify` tests).
ALTER TABLE transactions ADD COLUMN rail TEXT CHECK (rail IN ('atm', 'interest', 'cred', 'self'));

UPDATE transactions SET rail = CASE
    WHEN direction = 'debit' AND raw_text IS NOT NULL AND (
        ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*CASH WITHDRAWAL*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*CASH  WITHDRAWAL*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*CASH   WITHDRAWAL*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*[^A-Z0-9_]WITHDRAWN[^A-Z0-9_]ATM[^A-Z0-9_]*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*[^A-Z0-9_]WITHDRAWN[^A-Z0-9_]*[^A-Z0-9_]ATM[^A-Z0-9_]*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*[^A-Z0-9_]ATM[^A-Z0-9_]WDL[^A-Z0-9_]*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*[^A-Z0-9_]ATM[^A-Z0-9_]*[^A-Z0-9_]WDL[^A-Z0-9_]*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*[^A-Z0-9_]ATM[^A-Z0-9_]WITHDRAWAL[^A-Z0-9_]*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*[^A-Z0-9_]ATM[^A-Z0-9_]*[^A-Z0-9_]WITHDRAWAL[^A-Z0-9_]*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*[^A-Z0-9_]ATM[^A-Z0-9_]WITHDRAWN[^A-Z0-9_]*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*[^A-Z0-9_]ATM[^A-Z0-9_]*[^A-Z0-9_]WITHDRAWN[^A-Z0-9_]*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*[^A-Z0-9_]ATM[^A-Z0-9_]CASH[^A-Z0-9_]*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*[^A-Z0-9_]ATM[^A-Z0-9_]*[^A-Z0-9_]CASH[^A-Z0-9_]*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*[^A-Z0-9_]AT ATM[^A-Z0-9_]*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*[^A-Z0-9_]AT A ATM[^A-Z0-9_]*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*[^A-Z0-9_]AT AN ATM[^A-Z0-9_]*'
        OR ' ' || replace(replace(replace(upper(raw_text), char(10), ' '), char(13), ' '), char(9), ' ') || ' ' GLOB '*[^A-Z0-9_]NWD[^A-Z0-9_]*'
    ) THEN 'atm'
    WHEN instr(upper(raw_text), 'INTEREST') > 0 THEN 'interest'
    WHEN direction = 'credit' AND (
        rtrim(upper(merchant), ' ' || char(9) || char(10) || char(13)) GLOB '*PAID VIA CRE'
        OR rtrim(upper(merchant), ' ' || char(9) || char(10) || char(13)) GLOB '*PAID VIA CRED'
        OR rtrim(upper(merchant), ' ' || char(9) || char(10) || char(13)) GLOB '*PAID VIA CRE(VALUE DATE*)'
        OR rtrim(upper(merchant), ' ' || char(9) || char(10) || char(13)) GLOB '*PAID VIA CRED(VALUE DATE*)'
        OR rtrim(upper(merchant), ' ' || char(9) || char(10) || char(13)) GLOB '*PAID VIA CRE (VALUE DATE*)'
        OR rtrim(upper(merchant), ' ' || char(9) || char(10) || char(13)) GLOB '*PAID VIA CRED (VALUE DATE*)'
        OR rtrim(upper(raw_text), ' ' || char(9) || char(10) || char(13)) GLOB '*PAID VIA CRE'
        OR rtrim(upper(raw_text), ' ' || char(9) || char(10) || char(13)) GLOB '*PAID VIA CRED'
        OR rtrim(upper(raw_text), ' ' || char(9) || char(10) || char(13)) GLOB '*PAID VIA CRE(VALUE DATE*)'
        OR rtrim(upper(raw_text), ' ' || char(9) || char(10) || char(13)) GLOB '*PAID VIA CRED(VALUE DATE*)'
        OR rtrim(upper(raw_text), ' ' || char(9) || char(10) || char(13)) GLOB '*PAID VIA CRE (VALUE DATE*)'
        OR rtrim(upper(raw_text), ' ' || char(9) || char(10) || char(13)) GLOB '*PAID VIA CRED (VALUE DATE*)'
    ) THEN 'cred'
    WHEN ' ' || upper(raw_text) || ' ' GLOB '*[^A-Z0-9]SELF[^A-Z0-9]*' THEN 'self'
END
WHERE raw_text IS NOT NULL OR merchant IS NOT NULL;
