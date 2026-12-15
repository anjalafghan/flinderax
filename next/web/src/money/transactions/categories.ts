// The categories a transaction can be filed under: the server's `rules::alerts::CATEGORIES`, in the
// order the select shows them. `ingest::tests::the_web_lists_every_category` fails when they drift.

export const CATEGORIES: readonly { value: string; label: string }[] = [
  { value: "food", label: "Food" },
  { value: "groceries", label: "Groceries" },
  { value: "shopping", label: "Shopping" },
  { value: "transport", label: "Transport" },
  { value: "office_travel", label: "Office travel" },
  { value: "fuel", label: "Fuel" },
  { value: "bills", label: "Bills" },
  { value: "rent", label: "Rent" },
  { value: "subscriptions", label: "Subscriptions" },
  { value: "entertainment", label: "Entertainment" },
  { value: "health", label: "Health" },
  { value: "personal_care", label: "Personal care" },
  { value: "household", label: "Household" },
  { value: "education", label: "Education" },
  { value: "travel", label: "Travel" },
  { value: "dates", label: "Dates" },
  { value: "date_travel", label: "Date travel" },
  { value: "people", label: "People" },
  { value: "gifts", label: "Gifts" },
  { value: "donation", label: "Donation" },
  { value: "emi", label: "EMI" },
  { value: "emi_purchase", label: "Bought on EMI" },
  { value: "fees", label: "Fees" },
  { value: "cash", label: "Cash" },
  { value: "lent", label: "Lent" },
  { value: "transfer", label: "Transfer" },
  { value: "income", label: "Income" },
  { value: "investments", label: "Investments" },
  { value: "refund", label: "Refund" },
  { value: "other", label: "Other" },
  { value: "uncategorized", label: "Uncategorised" },
];

/** "personal_care" -> "Personal care"; an unknown word as it is. */
export const categoryLabel = (value: string) => CATEGORIES.find((c) => c.value === value)?.label ?? value;

/** The Dates filter: Dates spending and travel for a date. */
export const isDates = (category: string) => category === "dates" || category === "date_travel";
