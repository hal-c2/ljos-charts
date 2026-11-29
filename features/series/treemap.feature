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

  Scenario: A click on a node moves it to the middle
    # It already takes more than zoomToNodeRatio (0.32²) of the box, so it
    # keeps its size.
    When item 4 of series 0 is clicked
    And 1 second passes
    And the pointer moves to 320, 200
    Then the chart describes "views.0.target" as [0, 1]
    And the tooltip reads:
      """
      Disk
      nodeAb 6
      """

  Rule: A treemap cut off by its leaf depth drills in a level at a time
    # Sources:
    #   https://echarts.apache.org/en/option.html#series-treemap.leafDepth
    #   https://echarts.apache.org/en/option.html#series-treemap.breadcrumb

    Background:
      Given the demo "TreemapDrill" in the light palette
      And 1 second passes

    Scenario: Only the first level shows
      Then the chart shows 3 items
      And the chart describes "breadcrumbs" as [{"name": "Disk"}]

    Scenario: A click on a node drills into it
      When item 0 of series 0 is clicked
      And 1 second passes
      Then the events told are:
        | type      | name  |
        | hovered   | nodeB |
        | navigated |       |
        | clicked   | nodeB |
      And the chart shows 2 items
      And the chart describes "breadcrumbs" as [{"name": "Disk"}, {"name": "nodeB"}]

    Scenario: The breadcrumb goes back up
      When item 0 of series 0 is clicked
      And 1 second passes
      And the breadcrumb item "Disk" of series 0 is clicked
      And 1 second passes
      Then the last event has "path" ""
      And the chart shows 3 items
