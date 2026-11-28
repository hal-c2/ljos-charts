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
    Given a chart with the option:
      """json
      {
        "legend": {},
        "dataset": {
          "dimensions": ["product", "sales", "returns"],
          "source": [
            { "product": "Tea", "sales": 30, "returns": 3 },
            { "product": "Cake", "sales": 50, "returns": 8 }
          ]
        },
        "xAxis": { "type": "category" },
        "yAxis": {},
        "series": [{ "type": "bar" }, { "type": "bar" }]
      }
      """
    And 1 second passes
    Then the chart describes "legend" as [{"name": "sales", "selected": true}, {"name": "returns", "selected": true}]
    And the chart describes "items.1" as {"name": "Cake", "value": 50}
