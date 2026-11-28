# Sources:
#   https://echarts.apache.org/en/option.html#tooltip
#   https://echarts.apache.org/en/option.html#tooltip.trigger
#   https://echarts.apache.org/en/option.html#tooltip.formatter
#   https://echarts.apache.org/handbook/en/concepts/event/

Feature: The tooltip says what is under the pointer
  A tooltip follows the pointer over the chart. With trigger "axis" it lists every series at the
  category under the pointer; with trigger "item" it tells of the one item under it.

  Scenario: An axis tooltip lists every series at the category under the pointer
    Given the demo "Line"
    And 1 second passes
    When the pointer rests on item 3 of series 1
    Then the tooltip reads:
      """
      Thu
      Visits 934
      Sign-ups 334
      """

  Scenario: An item tooltip tells of the item under the pointer
    Given a chart with the option:
      """json
      {
        "tooltip": { "trigger": "item" },
        "xAxis": { "type": "category", "data": ["North", "East", "South", "West"] },
        "yAxis": { "type": "value" },
        "series": [{ "name": "Sales", "type": "bar", "data": [320, 410, 280, 390] }]
      }
      """
    And 1 second passes
    When the pointer rests on item 2 of series 0
    Then the tooltip reads:
      """
      Sales
      South 280
      """

  Scenario: A formatter template fills in the item's name and value
    Given the demo "Tooltip"
    And 1 second passes
    When the pointer rests on item 1 of series 0
    Then the tooltip reads:
      """
      East: 410 units
      """

  Scenario: The tooltip goes when the pointer leaves the chart
    Given the demo "Tooltip"
    And 1 second passes
    When the pointer rests on item 1 of series 0
    And the pointer leaves the chart
    Then no tooltip shows

  Scenario: Without a tooltip option nothing shows
    Given a chart with the option:
      """json
      {
        "xAxis": { "type": "category", "data": ["A", "B"] },
        "yAxis": {},
        "series": [{ "type": "bar", "data": [1, 2] }]
      }
      """
    And 1 second passes
    When the pointer rests on item 1 of series 0
    Then no tooltip shows

  Scenario: Moving from one item to the next tells the app of both
    Given the demo "Tooltip"
    And 1 second passes
    When the pointer rests on item 1 of series 0
    And the pointer rests on item 2 of series 0
    Then the events told are:
      | type      | name  |
      | mouseover | East  |
      | mouseout  | East  |
      | mouseover | South |

  Scenario: Clicking an item tells the app which it is
    Given the demo "Tooltip"
    And 1 second passes
    When item 3 of series 0 is clicked
    Then the last event is "click" of "West"
    And the last event has "seriesName" "Sales"
    And the last event has "value" 390

  Scenario: The pointer shows that an item can be clicked
    Given the demo "Tooltip"
    And 1 second passes
    When item 0 of series 0 is clicked
    Then the property "cursor" of the chart is "pointer"
