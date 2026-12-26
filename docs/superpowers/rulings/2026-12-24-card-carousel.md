# The card carousel, in 3D (24 Dec 2026)

**Asked for:** the old credit card carousel back (removed with the old app on 21 Dec), modelled in 3D from photos of the real cards, efficient, and cool.

**Approaches:**
- *Finished pictures from Blender* (chosen): looks real, costs nothing at rest, and the keepsake kit and player already exist.
- *Live 3D (WebGL)*: turns freely, but needs a library and keeps the phone's graphics chip busy.
- *The old flat faces*: quick, but gradients can never look like the real cards.

**Ruled:**
- The carousel heads the Cards page. The front card faces you, its neighbours angle inward behind it. It follows the finger, then settles; arrow keys and taps work too.
- Tapping the front card picks it up; a drag then turns it round to its back. A button, not the card, opens the card's own page.
- What is owed, the due date and the limit used stand under the front card as text from the first frame. The motion never delays a figure.
- A page loads one still per card. The turning frames load only when a card is picked up. Nothing runs at rest. Only `transform` and `opacity` move.
- A see-through part of a card is really see-through: the pictures carry alpha, and the page shows behind it.
- **Never in a model, picture, file or test:** a full card number, expiry date, CVV or the serial on the back. A card shows its last 4 digits at most.
- The repository is public, so photos, faces and pieces stay git-ignored. The pictures are data, put on a card by a command over `fly ssh` as keepsakes are, and served only to the card's signed-in owner.
- A side nobody photographed is a guess, and the owner is told which ones are.
- A card with no pictures gets a plain face in its own colours, so a new card works at once.
