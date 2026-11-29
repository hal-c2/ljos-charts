# Sources:
#   https://echarts.apache.org/en/option.html#grid
#   https://echarts.apache.org/en/option.html#grid.left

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
