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

  Rule: Every type that can be fed from a table names its columns
    # https://echarts.apache.org/en/option.html#series-line.encode
    # What makes one item of the type is what its columns are named by.

    Scenario Outline: An item is the columns its series names
      Given a chart of:
        """qml
        Dataset {
            id: table
            rows: [["day", "a", "b", "c", "d", "e"], ["Mon", 1, 2, 3, 4, 5], ["Tue", 2, 3, 4, 5, 6]]
        }
        <elements>
        """
      And 1 second passes
      Then the chart describes "items.1" as <item>

      Examples:
        | elements                                                                                                                                                                                                                                 | item                              |
        | CategoryAxis {} ValueAxis {} BarSeries { dataset: table; valueRole: "c" }                                                                                                                                                               | {"name": "Tue", "value": 4}       |
        | CategoryAxis {} ValueAxis {} CandlestickSeries { dataset: table; openRole: "b"; closeRole: "c"; lowRole: "a"; highRole: "e" }                                                                                                            | {"value": [3, 4, 2, 6]}           |
        | CategoryAxis {} ValueAxis {} CandlestickSeries { dataset: table; encode: ({ y: ["b", "c", "a", "e"] }) }                                                                                                                                 | {"value": [3, 4, 2, 6]}           |
        | CategoryAxis {} ValueAxis {} CandlestickSeries { dataset: table; openRole: "c"; encode: ({ y: ["b", "c", "a", "e"] }) }                                                                                                                 | {"value": [4, 4, 2, 6]}           |
        | CategoryAxis {} ValueAxis {} BoxplotSeries { dataset: table; medianRole: "d"; encode: ({ y: ["a", "b", "c", "d", "e"] }) }                                                                                                              | {"value": [2, 3, 5, 5, 6]}        |
        | CategoryAxis {} ValueAxis {} BoxplotSeries { dataset: table; minRole: "a"; q1Role: "b"; medianRole: "c"; q3Role: "d"; maxRole: "e" }                                                                                                     | {"value": [2, 3, 4, 5, 6]}        |
        | FunnelSeries { dataset: table; nameRole: "day"; valueRole: "d"; sort: "none" }                                                                                                                                                           | {"name": "Tue", "value": 5}       |
        | PieSeries { dataset: table; nameRole: "day"; valueRole: "d" }                                                                                                                                                                            | {"name": "Tue", "value": 5}       |
        | GaugeSeries { dataset: table; nameRole: "day"; valueRole: "d" }                                                                                                                                                                          | {"name": "Tue", "value": 5}       |
        | ParallelAxis { column: 0 } ParallelAxis { column: 1 } ParallelSeries { dataset: table; encode: ({ dim0: "c", dim1: "a" }) }                                                                                                              | {"value": [3, 1, "Mon", 2, 4, 5]} |

    Scenario Outline: Of several sources the first of the documented order is read
      # docs/DESIGN.md 2.2: items, dataset, model, source, arrays.
      Given a chart of:
        """qml
        Dataset {
            id: table
            rows: [["day", "a"], ["Mon", 1], ["Tue", 2]]
        }
        ChartData {
            id: columns
            Component.onCompleted: columns.setColumns({ x: [0, 1], value: [5, 6] })
        }
        ListModel {
            id: store
            ListElement { value: 3 }
            ListElement { value: 4 }
        }
        CategoryAxis {}
        ValueAxis {}
        <series>
        """
      And 1 second passes
      Then the chart describes "items.1.value" as <value>

      Examples:
        | series                                                                                                                       | value |
        | LineSeries { values: [7, 8]; source: columns; model: store; valueRole: "value"; items: [{ value: 9 }, { value: 10 }] }        | 10    |
        | LineSeries { values: [7, 8]; source: columns; dataset: table; items: [{ value: 9 }, { value: 10 }] }                          | 10    |
        | LineSeries { values: [7, 8]; source: columns; dataset: table }                                                                | 2     |
        | BarSeries { values: [7, 8]; dataset: table }                                                                                  | 2     |
        | LineSeries { values: [7, 8]; source: columns; model: store; valueRole: "value" }                                              | 4     |
        | LineSeries { values: [7, 8]; model: store; valueRole: "value" }                                                               | 4     |
        | LineSeries { values: [7, 8] }                                                                                                 | 8     |

    Scenario: A row added to the model of a series that reads a dataset is none of its items
      Given a chart of:
        """qml
        property int added: 0
        onAddedChanged: store.append({ value: 9 })
        Dataset {
            id: table
            rows: [["day", "a"], ["Mon", 1], ["Tue", 2]]
        }
        ListModel {
            id: store
            ListElement { value: 3 }
        }
        CategoryAxis {}
        ValueAxis {}
        LineSeries {
            dataset: table
            model: store
        }
        """
      And 1 second passes
      When the demo's "added" becomes 1
      And 1 second passes
      Then the chart shows 2 items

    Scenario: The cells of a heatmap have the values of their column
      Given a chart of:
        """qml
        Dataset {
            id: table
            rows: [["day", "part", "sold", "left"], ["Mon", "am", 1, 90], ["Tue", "am", 9, 10], ["Tue", "pm", 5, 50]]
        }
        CategoryAxis {}
        CategoryAxis {
            dimension: "y"
        }
        ColorScale {
            min: 0
            max: 10
            colors: ["#000000", "#ffffff"]
        }
        HeatmapSeries {
            dataset: table
            xRole: "day"
            yRole: "part"
            valueRole: "sold"
        }
        """
      And 1 second passes
      Then the chart describes "axes.0.ticks" as ["Mon", "Tue"]
      And the chart describes "axes.1.ticks" as ["am", "pm"]
      And the chart describes "items.2.color" as "rgba(128,128,128,1)"

    Scenario: A radar has a polygon per row
      Given a chart of:
        """qml
        Dataset {
            id: table
            rows: [["day", "a", "b", "c"], ["Mon", 1, 2, 3], ["Tue", 2, 3, 4]]
        }
        Legend {}
        RadarAxes {
            indicators: [{ name: "A", max: 9 }, { name: "B", max: 9 }, { name: "C", max: 9 }]
        }
        RadarSeries {
            dataset: table
            encode: ({ indicator_0: "c", indicator_1: "b", indicator_2: "a", itemName: "day" })
        }
        """
      And 1 second passes
      Then the chart describes "legend" as [{"name": "Mon", "selected": true}, {"name": "Tue", "selected": true}]
      And the chart describes "items.3.value" as [4, 3, 2]
