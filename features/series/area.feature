# Sources:
#   https://echarts.apache.org/en/option.html#series-line.areaStyle
#   https://echarts.apache.org/en/option.html#series-line.stack

Feature: Areas fill under their lines, and stacked series sit on each other
  A line with an area style fills down to the axis, or to the series under it when it is
  stacked. The tooltip tells each series' own value, not the stacked sum.

  Background:
    Given the demo "Area" in the light palette
    And 1 second passes

  Scenario: Each series draws one item per category
    Then the chart shows 7 items of series 0
    And the chart shows 7 items of series 2

  Scenario: The axis tooltip tells each series' own value
    When the pointer rests on item 3 of series 0
    Then the tooltip reads:
      """
      Thu
      Email 134
      Union Ads 234
      Video Ads 154
      """
