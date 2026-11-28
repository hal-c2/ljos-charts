# Sources:
#   https://echarts.apache.org/en/option.html#series-sankey

Feature: A sankey shows flows between nodes
  Nodes stand in columns by how far they are from a source; each link is a ribbon as thick as
  its value.

  Background:
    Given the demo "Sankey" in the light palette
    And 1 second passes

  Scenario: Nodes and links are items
    Then the chart shows 12 items

  Scenario: The pointer on a link tells where it flows
    When the pointer rests on item 6 of series 0
    Then the tooltip reads:
      """
      a > a1 5
      """
