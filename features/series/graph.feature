# Sources:
#   https://echarts.apache.org/en/option.html#series-graph
#   https://echarts.apache.org/en/option.html#series-graph.layout
#   https://echarts.apache.org/en/option.html#series-graph.top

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
    Given a chart of:
      """qml
      GraphSeries {
          layout: "force"
          nodes: [{ name: "a" }, { name: "b" }, { name: "c" }]
          links: [{ source: "a", target: "b" }, { source: "b", target: "c" }]
      }
      """
    And 2 seconds pass
    Then the chart shows 3 items

  Scenario: A circular graph keeps to the box it is given
    Given a chart of:
      """qml
      GraphSeries {
          layout: "circular"
          left: "0"
          right: "0"
          top: "0"
          bottom: "200"
          nodes: [{ name: "a" }, { name: "b" }]
      }
      """
    Then the chart describes "items.0.shape.cy" as 100
    And the chart describes "items.1.shape.cy" as 100

  Rule: A graph that roams pans by drag and zooms by wheel
    # https://echarts.apache.org/en/option.html#series-graph.roam

    Scenario: The wheel zooms about the pointer
      When the wheel turns 1 notch away from the person at 320, 200
      Then the chart describes "views.0.roam" as [-64, -40, 1.2]
      And the chart describes "items.2.shape.cx" as 320
      And the last event has "action" "roam"

    Scenario: A drag on the view moves it
      When the point 160, 60 is dragged by 40, 30 pixels
      Then the chart describes "views.0.roam" as [40, 30, 1]
      And the chart describes "items.2.shape.cx" as 360
      And the last event has "path" "40/30/1"

    Scenario: A click on a node is still a click
      When item 0 of series 0 is clicked
      Then the last event is "clicked" of "Node 1"
