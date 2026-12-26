"""Arjun's June 2026, as data.

Each event: (day, amount, via, kind, cat, what, opts)
  via:  hdfc | hdfc_dc (HDFC debit card XX5310) | icici | sbi | cash | millennia | amazon | sbicb | flipkart | ? (not stated)
  kind: spend | income | reimb | refund | cashback | lend | lend_back | invest | cardpay | atm | xfer
  cat:  the category a careful human accountant would give it (ground truth, not the app's list)
  opts: payee (name on the SMS), to (xfer/cardpay target), share (Arjun's own share), late (recorded on a later day),
        app_cat (category Arjun picks when he types it in by hand), link (what a reimbursement/refund belongs to)

How Arjun records it (a real user, not a spreadsheet):
  * anything that touched a bank account or card arrives as the bank's SMS, forwarded by his phone;
  * cash and "method not stated" items he types in by hand (no instrument: the app's manual form has none);
  * a few deliberate human mistakes are scripted in day_extras().
"""

E = []


def ev(day, amt, via, kind, cat, what, **o):
    E.append(dict(day=day, amt=amt, via=via, kind=kind, cat=cat, what=what, **o))


# ---- Week 1 -------------------------------------------------------------------------------
ev(1, 105000, "hdfc", "income", "salary", "Salary", payee="NEFT Cr-INFOVISTA TECHNOLOGIES PVT LTD")
ev(1, 22000, "hdfc", "spend", "rent", "Rent to landlord", payee="SURESH PATIL")
ev(1, 11000, "hdfc", "spend", "household", "Flat share: guard, maid, household", payee="KARAN MEHRA")
ev(1, 8500, "hdfc", "cardpay", "card payment", "HDFC Millennia bill", to="millennia", style="netbanking")
ev(1, 5000, "hdfc", "xfer", "transfer", "HDFC -> ICICI spending balance", to="icici")
ev(1, 10000, "hdfc", "invest", "investment", "SIP Nifty 50 index", payee="ACH-DR ICCL NIFTY50 INDEX SIP")
ev(1, 5000, "hdfc", "invest", "investment", "SIP small-cap", payee="ACH-DR ICCL SMALLCAP FUND SIP")
ev(1, 2499, "amazon", "spend", "car", "Car insurance renewal", payee="ACKO GENERAL INSURANCE")

ev(2, 85, "cash", "spend", "commute", "Auto to station", app_cat="transport")
ev(2, 50, "?", "spend", "commute", "Local train return ticket (UPI, app not stated)", app_cat="transport")
ev(2, 110, "hdfc", "spend", "commute", "Auto station -> office (GPay)", payee="SANTOSH YADAV")
ev(2, 90, "cash", "spend", "food", "Breakfast", app_cat="food", late=4)
ev(2, 180, "hdfc_dc", "spend", "food", "Lunch (HDFC debit card)", payee="ANNAPURNA CANTEEN")
ev(2, 160, "millennia", "spend", "food", "Evening coffee", payee="STARBUCKS")
ev(2, 420, "amazon", "spend", "food", "Swiggy dinner", payee="SWIGGY")
ev(2, 199, "millennia", "spend", "subscriptions", "Netflix", payee="NETFLIX")

ev(3, 1240, "amazon", "spend", "groceries", "Blinkit groceries", payee="BLINKIT")
ev(3, 1850, "icici", "spend", "utilities", "Electricity (PhonePe)", payee="ADANI ELECTRICITY MUMBAI")
ev(3, 399, "millennia", "spend", "shopping", "Phone charging cable", payee="CROMA")
ev(3, 500, "?", "spend", "relationship", "Sent Rhea money for her cab", app_cat="people")
ev(3, 250, "cash", "spend", "food", "Tea and snacks outing", app_cat="food")

ev(4, 245, "?", "spend", "commute", "Auto + train", app_cat="transport")
ev(4, 220, "?", "spend", "food", "Office lunch (UPI, app not stated)", app_cat="food")
ev(4, 380, "hdfc_dc", "spend", "health", "Medicines for flatmate", payee="WELLNESS FOREVER CHEMIST", share=0)
ev(4, 380, "?", "reimb", "reimbursement", "Flatmate pays back medicines", app_cat="people", link="medicines")
ev(4, 850, "sbicb", "spend", "food", "Dinner with colleagues", payee="BARBEQUE NATION")
ev(4, 200, "cash", "spend", "car", "Parking", app_cat="transport")

ev(5, 2500, "amazon", "spend", "fuel", "Petrol", payee="HP PETROL PUMP ANDHERI")
ev(5, 250, "cash", "spend", "car", "Car wash", app_cat="transport")
ev(5, 3800, "hdfc_dc", "spend", "car", "Car servicing", payee="MODI HYUNDAI MOTORS")
ev(5, 999, "sbicb", "spend", "utilities", "Internet bill", payee="HATHWAY BROADBAND")
ev(5, 780, "millennia", "spend", "food", "Pizza for him and Rhea", payee="DOMINOS PIZZA", share=480)
ev(5, 300, "?", "reimb", "reimbursement", "Rhea pays her share of pizza", app_cat="people", link="pizza")

ev(6, 1000, "?", "spend", "fuel", "Petrol top-up (UPI, app not stated)", app_cat="fuel")
ev(6, 650, "millennia", "spend", "dates", "Cafe breakfast with Rhea", payee="KALA GHODA CAFE")
ev(6, 2400, "flipkart", "spend", "shopping", "Shopping", payee="SHOPPERS STOP")
ev(6, 850, "millennia", "spend", "dates", "Movie tickets", payee="PVR INOX")
ev(6, 420, "cash", "spend", "dates", "Popcorn and drinks", app_cat="entertainment")
ev(6, 1850, "amazon", "spend", "dates", "Dinner with Rhea", payee="BASTIAN BANDRA", share=1150)
ev(6, 700, "icici", "reimb", "reimbursement", "Rhea pays towards dinner (PhonePe)", payee="RHEA SHARMA", link="dinner 6 Jun")
ev(6, 120, "cash", "spend", "car", "Parking", app_cat="transport")

ev(7, 280, "hdfc", "spend", "food", "Breakfast order (GPay)", payee="SWIGGY")
ev(7, 1600, "hdfc_dc", "spend", "groceries", "Groceries", payee="DMART ANDHERI")
ev(7, 450, "?", "spend", "household", "Laundry", app_cat="household")
ev(7, 299, "millennia", "spend", "entertainment", "In-game item", payee="GOOGLE PLAY")
ev(7, 3000, "hdfc", "spend", "family", "Sent parents money (bank transfer; HDFC assumed)", payee="RAJESH SINGH")
ev(7, 3000, "hdfc", "atm", "transfer", "ATM withdrawal", to="cash")

# ---- Week 2 -------------------------------------------------------------------------------
ev(8, 240, "?", "spend", "commute", "Auto + train", app_cat="transport")
ev(8, 180, "?", "spend", "food", "Lunch (UPI, app not stated)", app_cat="food")
ev(8, 130, "sbicb", "spend", "food", "Coffee", payee="BLUE TOKAI COFFEE")
ev(8, 1200, "hdfc_dc", "spend", "health", "Dentist", payee="SMILE DENTAL CLINIC")
ev(8, 350, "?", "spend", "food", "Swiggy dinner (payment not stated)", app_cat="food")

ev(9, 245, "?", "spend", "commute", "Office commute", app_cat="transport")
ev(9, 210, "?", "spend", "food", "Lunch", app_cat="food")
ev(9, 650, "millennia", "spend", "food", "Office team snacks", payee="THEOBROMA")
ev(9, 1499, "flipkart", "spend", "shopping", "New shirt", payee="MYNTRA")
ev(9, 2000, "millennia", "spend", "dates", "Anniversary restaurant advance", payee="THE BOMBAY CANTEEN")

ev(10, 7500, "icici", "spend", "household", "Washing machine repair", payee="SHREE SAI APPLIANCE REPAIR", share=3750)
ev(10, 850, "?", "spend", "groceries", "Emergency groceries via Blinkit (payment not stated)", app_cat="groceries")
ev(10, 550, "?", "spend", "household", "Kitchen plumbing", app_cat="household")
ev(10, 650, "?", "spend", "food", "Dinner for him and flatmate", app_cat="food")
ev(10, 3750, "?", "reimb", "reimbursement", "Flatmate pays half the washing machine repair", app_cat="people", link="washing machine")

ev(11, 240, "?", "spend", "commute", "Office commute", app_cat="transport")
ev(11, 190, "?", "spend", "food", "Lunch", app_cat="food")
ev(11, 899, "millennia", "spend", "shopping", "Office mouse", payee="AMAZON PAY INDIA")
ev(11, 399, "?", "spend", "subscriptions", "Spotify family contribution", app_cat="subscriptions")
ev(11, 470, "amazon", "spend", "food", "Food order", payee="ZOMATO")

ev(12, 480, "hdfc", "spend", "commute", "Uber in the rain (GPay)", payee="UBER INDIA")
ev(12, 240, "hdfc_dc", "spend", "food", "Lunch", payee="SUBWAY BKC")
ev(12, 1500, "sbicb", "spend", "gifts", "Friend's birthday gift", payee="ARCHIES GALLERY", share=1000)
ev(12, 1200, "cash", "spend", "social", "Drinks and snacks with friends", app_cat="food")
ev(12, 500, "cash", "reimb", "reimbursement", "Friend gives cash for the gift", app_cat="people", link="gift")

ev(13, 1800, "amazon", "spend", "fuel", "Petrol", payee="IOCL ANDHERI")
ev(13, 180, "?", "spend", "car", "Toll (FASTag)", app_cat="transport")
ev(13, 950, "millennia", "spend", "social", "Brunch", payee="SOCIAL BANDRA")
ev(13, 700, "sbicb", "spend", "social", "Bowling", payee="SMAAASH")
ev(13, 3600, "millennia", "spend", "social", "Group dinner (paid for 4)", payee="MAINLAND CHINA", share=900)
ev(13, 900, "?", "reimb", "reimbursement", "Friend 1 pays share of dinner", app_cat="people", link="group dinner")
ev(13, 180, "cash", "spend", "food", "Ice cream", app_cat="food")

ev(14, 1200, "hdfc_dc", "spend", "groceries", "Groceries", payee="NATURES BASKET")
ev(14, 149, "millennia", "spend", "entertainment", "Movie rental", payee="PRIME VIDEO")
ev(14, 420, "?", "spend", "food", "Lunch order (UPI, app not stated)", app_cat="food")
ev(14, 800, "?", "spend", "car", "Car interior cleaning", app_cat="transport")
ev(14, 5000, "hdfc", "xfer", "transfer", "Vacation savings HDFC -> SBI", to="sbi")

# ---- Week 3 -------------------------------------------------------------------------------
ev(15, 245, "?", "spend", "commute", "Commute", app_cat="transport")
ev(15, 190, "?", "spend", "food", "Lunch", app_cat="food")
ev(15, 650, "hdfc_dc", "spend", "personal care", "Haircut", payee="JAWED HABIB SALON")
ev(15, 900, "?", "reimb", "reimbursement", "Friend 2 pays share of dinner", app_cat="people", link="group dinner")
ev(15, 900, "?", "reimb", "reimbursement", "Friend 3 pays share of dinner", app_cat="people", link="group dinner")
ev(15, 520, "?", "spend", "food", "Dinner order", app_cat="food")

ev(16, 245, "?", "spend", "commute", "Auto + train", app_cat="transport")
ev(16, 200, "?", "spend", "food", "Office lunch", app_cat="food")
ev(16, 180, "millennia", "spend", "food", "Coffee", payee="STARBUCKS")
ev(16, 11500, "hdfc", "spend", "car loan EMI", "Car EMI auto-debit", payee="ACH-DR HDFC BANK AUTO LOAN EMI")
ev(16, 1200, "amazon", "spend", "health", "Gym membership", payee="CULT FIT")
ev(16, 720, "hdfc", "spend", "groceries", "Groceries (GPay)", payee="SHREE GANESH KIRANA")

ev(17, 2800, "flipkart", "spend", "shopping", "Shoes", payee="PUMA STORE")
ev(17, 310, "?", "spend", "food", "Lunch order", app_cat="food")
ev(17, 500, "?", "spend", "household", "Local electrician", app_cat="household")
ev(17, 350, "icici", "cashback", "cashback", "Promo cashback", payee="CASHBACK")
ev(17, 650, "?", "spend", "food", "Dinner order", app_cat="food")

ev(18, 245, "?", "spend", "commute", "Commute", app_cat="transport")
ev(18, 180, "?", "spend", "food", "Lunch", app_cat="food")
ev(18, 1200, "flipkart", "refund", "refund", "Refund for an earlier returned purchase", payee="AJIO", link="earlier purchase (not in June)")
ev(18, 3200, "millennia", "spend", "dates", "Birthday gift for Rhea", payee="MIA BY TANISHQ")
ev(18, 350, "?", "spend", "food", "Coffee and dessert", app_cat="food")

ev(19, 240, "?", "spend", "commute", "Office commute", app_cat="transport")
ev(19, 190, "?", "spend", "food", "Lunch", app_cat="food")
ev(19, 1850, "amazon", "spend", "car", "Car battery replacement", payee="AMARON BATTERY POINT")
ev(19, 1500, "?", "spend", "relationship", "Sent Rhea money for shopping trip", app_cat="people")
ev(19, 499, "millennia", "spend", "subscriptions", "Cloud storage", payee="GOOGLE ONE")
ev(19, 440, "?", "spend", "food", "Dinner order", app_cat="food")

ev(20, 4500, "amazon", "spend", "dates", "Anniversary hotel", payee="TAJ LANDS END", share=2500)
ev(20, 3800, "millennia", "spend", "dates", "Anniversary dinner", payee="MASQUE RESTAURANT", share=2800)
ev(20, 850, "cash", "spend", "dates", "Flowers", app_cat="dates")
ev(20, 2200, "sbicb", "spend", "dates", "Anniversary gifts", payee="FERNS N PETALS")
ev(20, 2000, "?", "reimb", "reimbursement", "Rhea's contribution to hotel", app_cat="people", link="hotel")
ev(20, 600, "?", "spend", "dates", "Cab", app_cat="transport")
ev(20, 450, "?", "spend", "dates", "Dessert", app_cat="food")

ev(21, 400, "?", "spend", "food", "Breakfast", app_cat="food")
ev(21, 1200, "?", "spend", "groceries", "Groceries", app_cat="groceries")
ev(21, 2000, "amazon", "spend", "fuel", "Refuel", payee="SHELL PETROL BANDRA")
ev(21, 250, "?", "spend", "car", "Parking", app_cat="transport")
ev(21, 750, "?", "spend", "family", "Family lunch", app_cat="food")
ev(21, 1000, "?", "reimb", "reimbursement", "Rhea's share of anniversary expenses", app_cat="people", link="anniversary dinner")

# ---- Week 4 -------------------------------------------------------------------------------
ev(22, 245, "?", "spend", "commute", "Office commute", app_cat="transport")
ev(22, 190, "?", "spend", "food", "Lunch", app_cat="food")
ev(22, 2000, "?", "spend", "family", "Father's medical consultation", app_cat="health")
ev(22, 2000, "?", "spend", "family", "Sent mother money", app_cat="people")
ev(22, 850, "?", "spend", "groceries", "Groceries", app_cat="groceries")
ev(22, 599, "millennia", "spend", "education", "Book", payee="AMAZON")

ev(23, 245, "?", "spend", "commute", "Commute", app_cat="transport")
ev(23, 220, "?", "spend", "food", "Lunch", app_cat="food")
ev(23, 150, "?", "spend", "food", "Coffee", app_cat="food")
ev(23, 1500, "?", "spend", "car", "Car parking annual pass", app_cat="transport")
ev(23, 480, "?", "spend", "food", "Dinner order", app_cat="food")
ev(23, 399, "?", "spend", "subscriptions", "Online learning subscription", app_cat="education")

ev(24, 750, "hdfc", "refund", "refund", "Refund for cancelled restaurant booking (GPay)", payee="EAZYDINER", link="booking not in June")
ev(24, 2400, "hdfc_dc", "spend", "household", "Water purifier service", payee="KENT RO SERVICE")
ev(24, 650, "?", "spend", "groceries", "Groceries", app_cat="groceries")
ev(24, 380, "?", "spend", "food", "Dinner order", app_cat="food")
ev(24, 1000, "?", "lend", "loan", "Short-term loan to a friend (due 30 Jun)", app_cat="lent")

ev(25, 245, "?", "spend", "commute", "Commute", app_cat="transport")
ev(25, 200, "?", "spend", "food", "Lunch", app_cat="food")
ev(25, 599, "millennia", "spend", "shopping", "Phone case", payee="FLIPKART")
ev(25, 1800, "?", "spend", "car", "Tyre puncture repair + alignment", app_cat="transport")
ev(25, 300, "cash", "spend", "food", "Snacks", app_cat="food")
ev(25, 999, "?", "spend", "utilities", "Broadband router replacement", app_cat="bills")

ev(26, 520, "?", "spend", "commute", "Uber to office", app_cat="transport")
ev(26, 250, "?", "spend", "food", "Lunch", app_cat="food")
ev(26, 1200, "?", "spend", "social", "Friend's birthday celebration", app_cat="food", share=800)
ev(26, 400, "?", "reimb", "reimbursement", "Colleague's share of celebration", app_cat="people", link="celebration")
ev(26, 550, "?", "spend", "food", "Dinner order", app_cat="food")
ev(26, 150, "?", "spend", "car", "Parking", app_cat="transport")

ev(27, 4200, "flipkart", "spend", "dates", "Mall shopping with Rhea", payee="LIFESTYLE STORES")
ev(27, 1100, "millennia", "spend", "dates", "Lunch with Rhea", payee="PIZZA EXPRESS")
ev(27, 600, "?", "spend", "fuel", "Petrol", app_cat="fuel")
ev(27, 300, "?", "spend", "car", "Parking", app_cat="transport")
ev(27, 950, "icici", "spend", "household", "Household items (PhonePe)", payee="HOME CENTRE")
ev(27, 750, "sbicb", "spend", "dates", "Movie", payee="PVR CINEMAS")

ev(28, 280, "?", "spend", "food", "Breakfast order", app_cat="food")
ev(28, 450, "?", "spend", "food", "Lunch order", app_cat="food")
ev(28, 620, "?", "spend", "food", "Dinner order", app_cat="food")
ev(28, 1100, "?", "spend", "groceries", "Groceries", app_cat="groceries")
ev(28, 250, "?", "spend", "household", "Laundry", app_cat="household")
ev(28, 2000, "hdfc", "atm", "transfer", "ATM withdrawal", to="cash")

ev(29, 245, "?", "spend", "commute", "Commute", app_cat="transport")
ev(29, 200, "?", "spend", "food", "Lunch", app_cat="food")
ev(29, 5000, "hdfc", "cardpay", "card payment", "HDFC Millennia payment (via CRED; HDFC assumed)", to="millennia", style="cred")
ev(29, 3000, "hdfc", "cardpay", "card payment", "ICICI Amazon Pay payment (HDFC assumed)", to="amazon", style="netbanking")
ev(29, 4000, "hdfc", "cardpay", "card payment", "SBI Cashback payment (GPay; HDFC assumed)", to="sbicb", style="upi")
ev(29, 3000, "icici", "xfer", "transfer", "ICICI -> HDFC consolidate", to="hdfc")
ev(29, 1000, "?", "lend_back", "loan repaid", "Friend repays the short-term loan", app_cat="lent", link="loan")

ev(30, 245, "?", "spend", "commute", "Commute", app_cat="transport")
ev(30, 190, "?", "spend", "food", "Lunch", app_cat="food")
ev(30, 2500, "icici", "income", "freelance", "Freelance payment", payee="NEFT-BRIGHTPIXEL STUDIO LLP")
ev(30, 1000, "?", "spend", "donation", "Friend's medical fundraiser", app_cat="donation")
ev(30, 500, "cash", "spend", "donation", "Neighbourhood event", app_cat="donation")
ev(30, 500, "?", "reimb", "reimbursement", "Flatmate's share of an earlier household purchase (which one not stated)", app_cat="people", link="unknown")
ev(30, 5000, "hdfc", "xfer", "transfer", "Vacation savings -> SBI (source HDFC assumed)", to="sbi")
ev(30, 2000, "hdfc", "invest", "investment", "One-time mutual fund", payee="ACH-DR ICCL FLEXICAP LUMPSUM")
ev(30, 350, "?", "spend", "food", "Dinner", app_cat="food")
