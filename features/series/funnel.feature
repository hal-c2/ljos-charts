# Sources:
#   https://echarts.apache.org/en/option.html#series-funnel

Feature: A funnel narrows with its values
  Each item is a trapezoid as wide as its value is between min and max, sorted widest first by
  default. Hiding an item in the legend closes the gap it leaves.

  Background:
    Given the demo "Funnel" in the light palette
    And 1 second passes

  Scenario: One trapezoid per item, widest at the top
    Then the chart shows 5 items
    And the chart describes "items.0.name" as "Show"

  Scenario: The tooltip follows its formatter
    When the pointer rests on item 1 of series 0
    Then the tooltip reads:
      """
      Funnel <br/>Inquiry : 40%
      """

  Scenario: A hidden item leaves the funnel
    When the legend item "Click" is clicked
    And 1 second passes
    Then the chart shows 4 items
