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

  Rule: A drag along an axis brushes an interval of it, and the rows outside it fade
    # https://echarts.apache.org/en/option.html#parallelAxis.areaSelectStyle
    # https://echarts.apache.org/en/option.html#series-parallel.inactiveOpacity
    # The price axis stands at x 80, from 0 at y 340 up to 20 at y 60.

    Scenario: A drag along an axis selects the values it passes
      When the point 80, 200 is dragged by 0, -160 pixels
      Then the chart describes "views.0.brush.0.interval" as [10, 20]
      And the last "navigated" event has "action" "brush"
      And the last "navigated" event has "path" "0/10/20"

    Scenario: A drag along a category axis selects the categories' indices
      When the point 560, 340 is dragged by 0, -140 pixels
      Then the chart describes "views.0.brush.0.dim" as 3
      And the chart describes "views.0.brush.0.interval" as [-0.5, 1.5]

    Scenario: A click on a brushed axis takes its interval away
      Given the point 80, 200 is dragged by 0, -160 pixels
      When the point 80, 300 is clicked
      Then the chart describes "views.0.brush" as []
      And the last event has "path" "0"

  Rule: The parallel area's margins place the axes
    # https://echarts.apache.org/en/option.html#parallel.left
    # ECharts leaves 80 pixels each side; a chart a phone's width wide
    # needs its axes nearer the edges, or their labels fall on each other.

    Scenario: The first axis stands at the area's left margin
      Given a chart of:
        """qml
        ParallelArea {
            left: "40"
            top: "20"
            right: "40"
            bottom: "40"
        }
        ParallelAxis {
            name: "Price"
            column: 0
        }
        ParallelAxis {
            name: "Weight"
            column: 1
        }
        ParallelSeries {
            rows: [[12.99, 100], [9.99, 80], [20, 120]]
        }
        """
      And 1 second passes
      When the point 40, 190 is dragged by 0, -170 pixels
      Then the chart describes "views.0.brush.0.interval" as [10, 20]

    Scenario: Each series is drawn between the axes of its area
      # https://echarts.apache.org/en/option.html#parallelAxis.parallelIndex
      Given a chart of:
        """qml
        ParallelArea {
            id: here
            left: "40"
            top: "20"
            right: "360"
            bottom: "40"
        }
        ParallelArea {
            id: there
            left: "360"
            top: "20"
            right: "40"
            bottom: "40"
        }
        ParallelAxis {
            parallelArea: here
            column: 0
        }
        ParallelAxis {
            parallelArea: here
            column: 1
        }
        ParallelAxis {
            parallelArea: there
            column: 0
        }
        ParallelAxis {
            parallelArea: there
            column: 1
        }
        ParallelSeries {
            name: "One"
            parallelArea: here
            rows: [[1, 2], [3, 4]]
        }
        ParallelSeries {
            name: "Two"
            parallelArea: there
            rows: [[12.99, 100], [9.99, 80], [20, 120]]
        }
        """
      And 1 second passes
      When the point 360, 190 is dragged by 0, -170 pixels
      Then the last "navigated" event has "path" "0/10/20"
