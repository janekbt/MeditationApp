## ADDED Requirements
### Requirement: The streak card says the same in both apps
The streak card SHALL say "new record" for a streak of more than one day that reaches the best streak, "best was N" when the best streak is longer, and "keep going" for a one-day streak, in both apps.

#### Scenario: A five-day streak that is the best
- **WHEN** the current streak is 5 days and the best streak is 5 days
- **THEN** the card says 5 days, new record
- **TEST** `meditate-core/src/insights.rs::the_streak_card_names_record_best_or_keep_going`

#### Scenario: A one-day streak after a longer best
- **WHEN** the current streak is 1 day and the best streak is 7 days
- **THEN** the card says 1 day, best was 7
- **TEST** `meditate-core/src/insights.rs::the_streak_card_names_record_best_or_keep_going`

#### Scenario: The very first day
- **WHEN** the current streak and the best streak are both 1 day
- **THEN** the card says 1 day, keep going
- **TEST** `meditate-core/src/insights.rs::the_streak_card_names_record_best_or_keep_going`

### Requirement: A trend goes up or down the same way in text and arrow
A week or 30-day trend card SHALL count practice that stayed the same or grew as up and less practice as down, for its wording and the phone's arrow alike.

#### Scenario: The same practice as last week
- **WHEN** this week's practice equals last week's
- **THEN** the card says 0% up, with an up arrow on the phone
- **TEST** `meditate-core/src/insights.rs::a_trend_of_zero_counts_as_up`

#### Scenario: Less practice than last week
- **WHEN** this week's practice is 12% below last week's
- **THEN** the card says 12% down, with a down arrow on the phone
- **TEST** `meditate-core/src/insights.rs::a_trend_of_zero_counts_as_up`

### Requirement: Stats tiles group large numbers and show a dash for none
The session count tile SHALL group its digits with the language's separator in both apps, and the session count and best streak tiles SHALL show "–" when there is nothing to count.

#### Scenario: 2875 sessions in German
- **WHEN** the app is in German and 2875 sessions are logged
- **THEN** the sessions tile shows 2.875, on Linux as on the phone
- **TEST** `meditate-core/src/format.rs::digits_group_by_the_given_separator`

#### Scenario: No streak yet
- **WHEN** no session is logged
- **THEN** the best streak and the sessions tiles show "–"
- **TEST** `meditate-core/src/format.rs::an_empty_tile_shows_a_dash`
