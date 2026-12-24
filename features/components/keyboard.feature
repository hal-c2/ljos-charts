# Sources:
#   https://echarts.apache.org/en/option.html#tooltip.trigger
#   https://echarts.apache.org/en/option.html#tooltip.axisPointer
#   https://www.w3.org/WAI/WCAG22/Understanding/keyboard.html
#   https://www.w3.org/WAI/WCAG22/Understanding/content-on-hover-or-focus.html

Feature: A chart's values can be read with the keyboard
  With the focus, the arrow keys move the axis pointer and its tooltip along the axis, Home and End
  take them to its ends, and Escape takes them away. ECharts has no keys of its own; they go where
  its pointer would.

  Scenario: The right arrow goes from category to category
    Given the demo "Line"
    And 1 second passes
    And the Tab key is pressed
    When the Right key is pressed 4 times
    Then the tooltip reads:
      """
      Thu
      Visits 934
      Sign-ups 334
      """

  Scenario: The left arrow goes back
    Given the demo "Line"
    And 1 second passes
    And the Tab key is pressed
    And the Right key is pressed 5 times
    When the Left key is pressed
    Then the tooltip reads:
      """
      Thu
      Visits 934
      Sign-ups 334
      """

  Scenario Outline: Home and End go to the first and the last category
    Given a chart of:
      """qml
      Tooltip {
          trigger: "axis"
      }
      CategoryAxis {
          categories: ["Mon", "Tue", "Wed"]
      }
      ValueAxis {}
      BarSeries {
          name: "Shop"
          values: [3, 5, 4]
      }
      """
    And 1 second passes
    And the Tab key is pressed
    And the Right key is pressed 2 times
    When the <key> key is pressed
    Then the tooltip reads:
      """
      <at>
      Shop <value>
      """

    Examples:
      | key  | at  | value |
      | Home | Mon | 3     |
      | End  | Wed | 4     |

  Scenario: Escape hides the tooltip
    Given the demo "Line"
    And 1 second passes
    And the Tab key is pressed
    And the Right key is pressed
    And the tooltip reads:
      """
      Mon
      Visits 820
      Sign-ups 320
      """
    When the Escape key is pressed
    Then no tooltip shows

  Scenario: The tooltip the keys moved goes with the focus
    Given the demo "Line"
    And 1 second passes
    And the Tab key is pressed
    And the Right key is pressed
    And the tooltip reads:
      """
      Mon
      Visits 820
      Sign-ups 320
      """
    When the demo's "chart.focus" becomes false
    Then no tooltip shows

  Scenario: With an item tooltip the arrows go from item to item
    Given the demo "Tooltip"
    And 1 second passes
    And the Tab key is pressed
    When the Right key is pressed 2 times
    Then the tooltip reads:
      """
      East: 410 units
      """

  Scenario: A click on a chart in the tab order gives it the keys
    Given the demo "Tooltip"
    And 1 second passes
    And item 0 of series 0 is clicked
    When the Right key is pressed
    Then the tooltip reads:
      """
      East: 410 units
      """

  Scenario: The keys go on from an item whose value changed
    Given a chart of:
      """qml
      property var sold: [3, 5, 4, 6]
      Tooltip {
          trigger: "item"
          formatter: "{b}: {c}"
      }
      CategoryAxis {
          categories: ["A", "B", "C", "D"]
      }
      ValueAxis {}
      BarSeries {
          values: sold
      }
      """
    And 1 second passes
    And the Tab key is pressed
    And the Right key is pressed 3 times
    When the demo's "sold" becomes [3, 5, 2, 6]
    And 1 second passes
    Then the tooltip reads:
      """
      C: 2
      """
    When the Right key is pressed
    Then the tooltip reads:
      """
      D: 6
      """
    And the events told are:
      | type      | name |
      | hovered   | A    |
      | unhovered | A    |
      | hovered   | B    |
      | unhovered | B    |
      | hovered   | C    |
      | unhovered | C    |
      | hovered   | D    |

  Scenario: The tooltip stays on its category when more come
    Given a chart of:
      """qml
      property var names: ["A", "B", "C", "D", "E"]
      property var sold: [1, 2, 3, 4, 5]
      Tooltip {
          trigger: "axis"
      }
      CategoryAxis {
          categories: names
      }
      ValueAxis {}
      BarSeries {
          name: "Shop"
          values: sold
      }
      """
    And 1 second passes
    And the Tab key is pressed
    And the End key is pressed
    When the demo's "names" becomes ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J"]
    And the demo's "sold" becomes [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
    And 1 second passes
    Then the tooltip reads:
      """
      E
      Shop 5
      """
    When the Right key is pressed
    Then the tooltip reads:
      """
      F
      Shop 6
      """

  Scenario: The tooltip stays on its category when the plot becomes smaller
    Given a chart of:
      """qml
      property string edge: "0%"
      Tooltip {
          trigger: "axis"
      }
      PlotArea {
          right: edge
      }
      CategoryAxis {
          categories: ["A", "B", "C", "D", "E"]
      }
      ValueAxis {}
      BarSeries {
          name: "Shop"
          values: [1, 2, 3, 4, 5]
      }
      """
    And 1 second passes
    And the Tab key is pressed
    And the Right key is pressed 4 times
    When the demo's "edge" becomes "60%"
    And 1 second passes
    Then the tooltip reads:
      """
      D
      Shop 4
      """
    When the Right key is pressed
    Then the tooltip reads:
      """
      E
      Shop 5
      """

  Scenario: The keys stop where the function has a gap to tell of
    Given a chart of:
      """qml
      Tooltip {
          trigger: "axis"
          formatter: points => points.map(p => p.value === null ? "Not sampled" : "Sampled").join()
      }
      TimeAxis {
          dimension: "x"
      }
      ValueAxis {}
      LineSeries {
          xValues: [1000, 2000, 3000]
          values: [1, null, 3]
      }
      """
    And 1 second passes
    And the Tab key is pressed
    When the Right key is pressed 2 times
    Then the tooltip reads:
      """
      Not sampled
      """

  Scenario: The focus gone before the tooltip was drawn takes it along
    Given the demo "Line"
    And 1 second passes
    And the Tab key is pressed
    And the Right key is pressed
    When the demo's "chart.focus" becomes false
    Then no tooltip shows

  Scenario Outline: Up and down go to the plot area over and under
    # Across the axis the keys keep the category; the last plot area does
    # not take the key, so that it can scroll the page.
    Given a chart of:
      """qml
      Tooltip {
          trigger: "axis"
      }
      PlotArea {
          id: over
          bottom: "60%"
      }
      PlotArea {
          id: under
          top: "60%"
      }
      CategoryAxis {
          id: overX
          plotArea: over
          categories: ["A", "B", "C"]
      }
      ValueAxis {
          id: overY
          plotArea: over
      }
      CategoryAxis {
          id: underX
          plotArea: under
          dimension: "x"
          categories: ["A", "B", "C"]
      }
      ValueAxis {
          id: underY
          plotArea: under
          dimension: "y"
      }
      LineSeries {
          name: "Price"
          xAxis: overX
          yAxis: overY
          values: [1, 2, 3]
      }
      BarSeries {
          name: "Volume"
          xAxis: underX
          yAxis: underY
          values: [40, 50, 60]
      }
      """
    And 1 second passes
    And the Tab key is pressed
    And the Right key is pressed 2 times
    When the Down key is pressed <down> times
    And the Up key is pressed <up> times
    Then the tooltip reads:
      """
      B
      <series>
      """

    Examples:
      | down | up | series     |
      | 1    | 0  | Volume: 50 |
      | 2    | 0  | Volume: 50 |
      | 1    | 1  | Price: 2   |
