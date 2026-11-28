# Sources:
#   https://echarts.apache.org/en/option.html#series-sunburst

Feature: A sunburst gives each depth a ring
  A node's sector is as wide as its share of its parent's; children sit in the ring outside.

  Background:
    Given the demo "Sunburst" in the light palette
    And 1 second passes

  Scenario: Every node is an item
    Then the chart shows 13 items

  Scenario: The first ring splits the circle by value
    Then the chart describes "items.0.name" as "Grandpa"

  Scenario: The pointer on a sector tells its value
    When the pointer rests on item 0 of series 0
    Then the tooltip reads:
      """
      Grandpa 25
      """
