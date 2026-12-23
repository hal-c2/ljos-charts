# Sources:
#   https://echarts.apache.org/en/option.html#tooltip
#   https://echarts.apache.org/en/option.html#tooltip.trigger
#   https://echarts.apache.org/en/option.html#tooltip.formatter
#   https://echarts.apache.org/handbook/en/concepts/event/

Feature: The tooltip says what is under the pointer
  A tooltip follows the pointer over the chart. With trigger "axis" it lists every series at the
  category under the pointer; with trigger "item" it tells of the one item under it.

  Scenario: An axis tooltip lists every series at the category under the pointer
    Given the demo "Line"
    And 1 second passes
    When the pointer rests on item 3 of series 1
    Then the tooltip reads:
      """
      Thu
      Visits 934
      Sign-ups 334
      """

  Scenario: An item tooltip tells of the item under the pointer
    Given a chart of:
      """qml
      Tooltip {
          trigger: "item"
      }
      CategoryAxis {
          categories: ["North", "East", "South", "West"]
      }
      ValueAxis {}
      BarSeries {
          name: "Sales"
          values: [320, 410, 280, 390]
      }
      """
    And 1 second passes
    When the pointer rests on item 2 of series 0
    Then the tooltip reads:
      """
      Sales
      South 280
      """

  Scenario: An item tooltip names a line's point by its category
    Given a chart of:
      """qml
      Tooltip {
          trigger: "item"
      }
      CategoryAxis {
          categories: ["North", "East", "South", "West"]
      }
      ValueAxis {}
      LineSeries {
          name: "Sales"
          values: [320, 410, 280, 390]
      }
      """
    And 1 second passes
    When the pointer rests on item 2 of series 0
    Then the tooltip reads:
      """
      Sales
      South 280
      """

  Scenario: A formatter template fills in the item's name and value
    Given the demo "Tooltip"
    And 1 second passes
    When the pointer rests on item 1 of series 0
    Then the tooltip reads:
      """
      East: 410 units
      """

  Scenario: The tooltip goes when the pointer leaves the chart
    Given the demo "Tooltip"
    And 1 second passes
    When the pointer rests on item 1 of series 0
    And the pointer leaves the chart
    Then no tooltip shows

  Scenario: Without a tooltip option nothing shows
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["A", "B"]
      }
      ValueAxis {}
      BarSeries {
          values: [1, 2]
      }
      """
    And 1 second passes
    When the pointer rests on item 1 of series 0
    Then no tooltip shows

  Scenario: Moving from one item to the next tells the app of both
    Given the demo "Tooltip"
    And 1 second passes
    When the pointer rests on item 1 of series 0
    And the pointer rests on item 2 of series 0
    Then the events told are:
      | type      | name  |
      | hovered   | East  |
      | unhovered | East  |
      | hovered   | South |

  Scenario: Clicking an item tells the app which it is
    Given the demo "Tooltip"
    And 1 second passes
    When item 3 of series 0 is clicked
    Then the last event is "clicked" of "West"
    And the last event has "seriesName" "Sales"
    And the last event has "value" 390

  Scenario: The pointer shows that an item can be clicked
    Given the demo "Tooltip"
    And 1 second passes
    When item 0 of series 0 is clicked
    Then the property "cursor" of the chart is "pointer"

  Scenario: A function writes an axis tooltip from the points at the pointer
    Given a chart of:
      """qml
      Tooltip {
          trigger: "axis"
          formatter: points => points[0].axisValueLabel + "\nTotal " + points.reduce((sum, p) => sum + p.value, 0)
      }
      CategoryAxis {
          categories: ["Mon", "Tue"]
      }
      ValueAxis {}
      BarSeries {
          name: "Shop"
          values: [3, 5]
      }
      BarSeries {
          name: "Online"
          values: [4, 6]
      }
      """
    And 1 second passes
    When the pointer rests on item 1 of series 0
    Then the tooltip reads:
      """
      Tue
      Total 11
      """

  Scenario: A function writes an item tooltip from the item
    Given a chart of:
      """qml
      Tooltip {
          trigger: "item"
          formatter: point => point.seriesName + ", " + point.name + ": " + point.value.toFixed(1) + " MB"
      }
      CategoryAxis {
          categories: ["Mon", "Tue"]
      }
      ValueAxis {}
      BarSeries {
          name: "Disk"
          values: [3, 5]
      }
      """
    And 1 second passes
    When the pointer rests on item 1 of series 0
    Then the tooltip reads:
      """
      Disk, Tue: 5.0 MB
      """

  Scenario: The function is told of a series that has no value there
    Given a chart of:
      """qml
      Tooltip {
          trigger: "axis"
          formatter: points => points.map(p => p.seriesName + ": " + (p.value === null ? "Not sampled" : p.value)).join("\n")
      }
      CategoryAxis {
          categories: ["Mon", "Tue", "Wed"]
      }
      ValueAxis {}
      LineSeries {
          name: "Disk"
          values: [3, null, 4]
      }
      LineSeries {
          name: "Memory"
          values: [1, 2, 3]
      }
      """
    And 1 second passes
    When the pointer rests on item 1 of series 1
    Then the tooltip reads:
      """
      Disk: Not sampled
      Memory: 2
      """

  Scenario: The function is told the name a dataset gives a series
    Given a chart of:
      """qml
      Tooltip {
          trigger: "axis"
          formatter: points => points.map(p => p.seriesName + " " + p.name).join("; ")
      }
      CategoryAxis {}
      ValueAxis {}
      Dataset {
          id: sales
          rows: [["product", "2015", "2016"], ["Tea", 3, 4], ["Milk", 5, 6]]
      }
      BarSeries {
          dataset: sales
      }
      BarSeries {
          dataset: sales
      }
      """
    And 1 second passes
    When the pointer rests on item 1 of series 0
    Then the tooltip reads:
      """
      2015 Milk; 2016 Milk
      """

  Scenario: The tooltip follows a property its function reads
    Given a chart of:
      """qml
      property string unit: "MB"
      Tooltip {
          trigger: "axis"
          formatter: points => points[0].value + " " + unit
      }
      CategoryAxis {
          categories: ["Mon", "Tue"]
      }
      ValueAxis {}
      BarSeries {
          values: [3, 5]
      }
      """
    And 1 second passes
    And the pointer rests on item 1 of series 0
    When the demo's "unit" becomes "GB"
    Then the tooltip reads:
      """
      5 GB
      """

  Scenario: A function that makes empty text shows no box
    Given a chart of:
      """qml
      Tooltip {
          trigger: "axis"
          formatter: points => ""
      }
      CategoryAxis {
          categories: ["Mon", "Tue"]
      }
      ValueAxis {}
      BarSeries {
          values: [3, 5]
      }
      """
    And 1 second passes
    When the pointer rests on item 1 of series 0
    Then no tooltip shows

  Scenario: A tooltip whose function throws reads as without one
    Given a chart of:
      """qml
      Tooltip {
          trigger: "axis"
          formatter: points => points[7].value
      }
      CategoryAxis {
          categories: ["Mon", "Tue"]
      }
      ValueAxis {}
      BarSeries {
          name: "Shop"
          values: [3, 5]
      }
      """
    And 1 second passes
    When the pointer rests on item 1 of series 0
    Then the tooltip reads:
      """
      Tue
      Shop 5
      """
    And the log has 1 warning with "the Tooltip's formatter threw"
