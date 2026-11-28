# Sources:
#   https://echarts.apache.org/en/option.html#parallel
#   https://echarts.apache.org/en/option.html#parallelAxis
#   https://echarts.apache.org/en/option.html#series-parallel

Feature: Parallel coordinates draw each row across its axes
  Each parallelAxis is a vertical axis of its dimension; a row is a line through its value on
  each.

  Background:
    Given the demo "Parallel" in the light palette
    And 1 second passes

  Scenario: Each row is an item on every axis
    Then the chart shows 12 items

  Scenario: The pointer on a row tells all its values
    When the pointer rests on item 0 of series 0
    Then the tooltip reads:
      """
      Price: 12.99, Net Weight: 100, Amount: 82, Score: Good
      """
