# Sources:
#   https://echarts.apache.org/en/option.html#series-treemap

Feature: A treemap gives each node a rectangle as large as its value
  The rectangles are squarified and nest: a node's children share its rectangle, and
  it is the innermost rectangles the pointer finds.

  Background:
    Given the demo "Treemap" in the light palette
    And 1 second passes

  Scenario: The deepest visible nodes are the items
    Then the chart shows 4 items

  Scenario: The pointer on a rectangle tells its value
    When the pointer rests on item 2 of series 0
    Then the tooltip reads:
      """
      Disk
      nodeBa1 20
      """
