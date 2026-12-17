## ADDED Requirements
### Requirement: The laptop Log changes only the cards a change touches
On the laptop, a delete, Undo, delete going through, Load more or save in the Log SHALL leave every other card and day section where it is, so a long Log does not freeze.

#### Scenario: Several pages loaded, then a delete, Undo and Load more
- **WHEN** several pages are loaded and a card is deleted, brought back with Undo, deleted for good, and Load more is pressed
- **THEN** the other cards and the day sections are the same widgets as before, each day shows its cards in order with the right caption under one header (also a day split by a page), and a day left empty is gone until Undo brings it back
- **TEST** `meditate-gtk/src/log/mod.rs::a_log_change_keeps_the_cards_it_does_not_touch`

#### Scenario: A change after midnight
- **WHEN** the Log stayed open past midnight and a card is deleted, saved or loaded
- **THEN** every day kept on the feed reads its header anew, so yesterday's day no longer says "Today"
- **TEST** `meditate-gtk/src/log/mod.rs::a_log_change_keeps_the_cards_it_does_not_touch`

#### Scenario: Seen on the Librem 5
- **WHEN** ten pages are loaded and a card is deleted, Undo pressed, a delete goes through, Load more pressed and a note saved
- **THEN** each step costs about as much as with one page loaded, and the main thread replies within 0.5 s (the rest is drawing, not the Log)
- **MANUAL** stall timing needs the real phone
