# Sources:
#   https://echarts.apache.org/en/option.html#grid
#   https://echarts.apache.org/en/option.html#grid.left
#   https://echarts.apache.org/en/option.html#grid.containLabel
#   https://echarts.apache.org/en/option.html#grid.outerBounds

Feature: The grid is where a cartesian chart plots
  The grid takes the chart's size less its margins. Margins are pixels or percentages of the
  chart, and the grid follows the chart when it is resized.

  Scenario: Margins in pixels leave the rest to the grid
    Given a chart of:
      """qml
      PlotArea {
          left: "40"
          top: "30"
          right: "20"
          bottom: "50"
      }
      CategoryAxis {
          categories: ["A", "B"]
      }
      ValueAxis {}
      BarSeries {
          values: [1, 2]
      }
      """
    And 1 second passes
    Then the chart describes "grids.0" as {"x": 40, "y": 30, "width": 580, "height": 320}

  Scenario: Margins in percent are of the chart's size
    Given a chart of:
      """qml
      PlotArea {
          left: "10%"
          top: "10%"
          right: "10%"
          bottom: "10%"
      }
      CategoryAxis {
          categories: ["A", "B"]
      }
      ValueAxis {}
      BarSeries {
          values: [1, 2]
      }
      """
    And 1 second passes
    Then the chart describes "grids.0" as {"x": 64, "y": 40, "width": 512, "height": 320}

  Scenario: A grid that contains its labels keeps the end labels inside the margins
    A line's first and last category sit on the grid's edges, so their labels are half outside it.
    The grid makes room for them along the axis as well as beside it.
    Given a chart of:
      """qml
      PlotArea {
          left: "8"
          top: "32"
          right: "24"
          bottom: "40"
          containLabel: true
      }
      CategoryAxis {
          categories: ["2026-12-01", "2026-12-02", "2026-12-03", "2026-12-04", "2026-12-05", "2026-12-06", "2026-12-07"]
          boundaryGap: false
      }
      ValueAxis {}
      LineSeries {
          values: [3, 9, 4, 12, 7, 5, 10]
      }
      """
    And 1 second passes
    Then the labels of axis "x0" read ["2026-12-01", "2026-12-02", "2026-12-03", "2026-12-04", "2026-12-05", "2026-12-06", "2026-12-07"]
    And every label of axis "x0" lies between x 8 and 616
    And every label of axis "y0" lies between y 32 and 360
