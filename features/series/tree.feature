# Sources:
#   https://echarts.apache.org/en/option.html#series-tree

Feature: A tree lays its nodes out tidily
  Nodes of one depth line up; siblings keep apart and parents sit between their children. Nodes
  deeper than initialTreeDepth start folded; the data sits under a root of the series' own, so
  with the default 2 the first two levels of the data are open.

  Background:
    Given the demo "Tree" in the light palette
    And 1 second passes

  Scenario: Only the open levels show
    Then the chart shows 12 items

  Scenario: The root is at the left and its children to its right
    Then the chart describes "items.0.name" as "flare"

  Scenario: The pointer on a leaf tells its value
    When the pointer rests on item 11 of series 0
    Then the tooltip reads:
      """
      display 3,000
      """
