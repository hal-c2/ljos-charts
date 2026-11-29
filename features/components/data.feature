# Sources:
#   https://echarts.apache.org/en/option.html#series-scatter.data
#   https://echarts.apache.org/en/api.html#echartsInstance.appendData
#   https://doc.qt.io/qt-6/qml-qtqml-models-listmodel.html

Feature: A series reads its data from arrays, a model or columns held in Rust
  A series takes typed arrays, an item model read by its roles, or a ChartData that holds
  columns of numbers in Rust. Rows added to the end of a model or a ChartData reach the
  chart as the new rows only, and the chart draws them.

  Scenario: A series reads a model by its roles
    Given a chart of:
      """qml
      ValueAxis {}
      ValueAxis {}
      ListModel {
          id: rows
          ListElement { day: 1; sales: 10 }
          ListElement { day: 2; sales: 20 }
          ListElement { day: 3; sales: 15 }
      }
      ScatterSeries {
          model: rows
          xRole: "day"
          valueRole: "sales"
      }
      """
    And 1 second passes
    Then the chart shows 3 items
    And the chart describes "items.1.value" as [2, 20]

  Scenario: A row appended to the model is a new point
    Given a chart of:
      """qml
      property int added: 0
      onAddedChanged: rows.append({ day: 3 + added, sales: 5 * added })
      ValueAxis {}
      ValueAxis {}
      ListModel {
          id: rows
          ListElement { day: 1; sales: 10 }
          ListElement { day: 2; sales: 20 }
      }
      ScatterSeries {
          model: rows
          xRole: "day"
          valueRole: "sales"
      }
      """
    And 1 second passes
    When the demo's "added" becomes 1
    And 1 second passes
    Then the chart shows 3 items
    And the chart describes "items.2.value" as [4, 5]

  Scenario: A script hands a ChartData whole columns, and then more rows
    Given a chart of:
      """qml
      property int added: 0
      onAddedChanged: points.appendColumns({ x: [10], y: [100] })
      Component.onCompleted: points.setColumns({ x: [1, 2, 3], y: [10, 20, 30] })
      ValueAxis {}
      ValueAxis {}
      ChartData { id: points }
      ScatterSeries {
          source: points
          xRole: "x"
          valueRole: "y"
      }
      """
    And 1 second passes
    Then the chart shows 3 items
    When the demo's "added" becomes 1
    And 1 second passes
    Then the chart shows 4 items
    And the chart describes "items.3.value" as [10, 100]
