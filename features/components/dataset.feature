# Sources:
#   https://echarts.apache.org/en/option.html#dataset
#   https://echarts.apache.org/handbook/en/concepts/dataset/

Feature: A dataset feeds the series from one table
  A dataset is a table whose first row names its columns. With no encoding, the first column is
  the category axis and each series takes the next column in turn, named after it.

  Scenario: Each series takes the next column, named by the header
    Given the demo "Dataset"
    And 1 second passes
    Then the chart describes "legend" as [{"name": "2015", "selected": true}, {"name": "2016", "selected": true}, {"name": "2017", "selected": true}]
    And the chart describes "axes.0.ticks" as ["Matcha Latte", "Milk Tea", "Cheese Cocoa", "Walnut Brownie"]

  Scenario: An item of a dataset series has its row's value in its column
    Given the demo "Dataset"
    And 1 second passes
    When the pointer rests on item 2 of series 1
    Then the tooltip reads:
      """
      2016
      Cheese Cocoa 65.2
      """

  Scenario: Rows given as objects are read by the dimensions
    Given a chart of:
      """qml
      Legend {}
      CategoryAxis {}
      ValueAxis {}
      Dataset {
          id: dataset0
          rows: [{ product: "Tea", returns: 3, sales: 30 }, { product: "Cake", returns: 8, sales: 50 }]
          dimensions: ["product", "sales", "returns"]
      }
      BarSeries {
          dataset: dataset0
      }
      BarSeries {
          dataset: dataset0
      }
      """
    And 1 second passes
    Then the chart describes "legend" as [{"name": "sales", "selected": true}, {"name": "returns", "selected": true}]
    And the chart describes "items.1" as {"name": "Cake", "value": 50}

  Scenario: A series takes a row where it is told to go by rows
    Given a chart of:
      """qml
      CategoryAxis {}
      ValueAxis {}
      Dataset {
          id: dataset0
          rows: [["", "Tea", "Cake", "Milk"], ["sales", 30, 50, 20]]
      }
      BarSeries {
          dataset: dataset0
          seriesLayoutBy: "row"
      }
      """
    And 1 second passes
    Then the chart describes "axes.0.ticks" as ["Tea", "Cake", "Milk"]
    And the chart describes "items.1.value" as 50
