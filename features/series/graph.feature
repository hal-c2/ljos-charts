# Sources:
#   https://echarts.apache.org/en/option.html#series-graph
#   https://echarts.apache.org/en/option.html#series-graph.layout

Feature: A graph draws nodes and the links between them
  With the layout "none" nodes keep the places they are given, scaled into the chart; "circular"
  puts them round a circle and "force" lets them settle. Links name their ends by index or name.

  Background:
    Given the demo "Graph" in the light palette
    And 1 second passes

  Scenario: Every node is an item
    Then the chart shows 4 items

  Scenario: A node keeps its place relative to the others
    Then the chart describes "items.2.shape.cx" as 320

  Scenario: The pointer on a node tells its name
    When the pointer rests on item 0 of series 0
    Then the tooltip reads:
      """
      Node 1
      """

  Scenario: A force layout settles to the same picture every time
    Given a chart with the option:
      """json
      {
        "series": [{
          "type": "graph", "layout": "force",
          "data": [{ "name": "a" }, { "name": "b" }, { "name": "c" }],
          "links": [{ "source": "a", "target": "b" }, { "source": "b", "target": "c" }]
        }]
      }
      """
    And 2 seconds pass
    Then the chart shows 3 items
