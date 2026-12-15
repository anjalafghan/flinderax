-- The import copied people.last_contact_on and the old touches separately, so a person could have a
-- last catch-up day with no catch-up row behind it. Undoing a catch-up recomputes that day from the
-- rows, which would have lost it. This gives each such day a row of its own (id `last-contact-<person>`),
-- so last_contact_on is always the latest catch-up day, or NULL. Safe to run again: it adds a row
-- only where none on or after the day exists.
INSERT INTO catch_ups (catch_up_id, user_id, person_id, on_day, note, created_at)
SELECT 'last-contact-' || p.person_id, p.user_id, p.person_id, p.last_contact_on, '', p.created_at
  FROM people p
 WHERE p.last_contact_on IS NOT NULL
   AND NOT EXISTS (SELECT 1 FROM catch_ups c WHERE c.person_id = p.person_id AND c.on_day >= p.last_contact_on);
