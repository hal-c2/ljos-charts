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
      | down | up | series    |
      | 1    | 0  | Volume 50 |
      | 2    | 0  | Volume 50 |
      | 1    | 1  | Price 2   |

  Rule: Every plot area with something to stop at is reached
    # Along the axis the keys go on into the next plot area; across it they
    # go to the nearest one that way.

    Scenario Outline: Between four plot areas
      Given a chart of:
        """qml
        Tooltip {
            trigger: "axis"
        }
        PlotArea { id: nw; right: "55%"; bottom: "55%" }
        PlotArea { id: ne; left: "55%"; bottom: "55%" }
        PlotArea { id: sw; right: "55%"; top: "55%" }
        PlotArea { id: se; left: "55%"; top: "55%" }
        CategoryAxis { id: nwX; dimension: "x"; plotArea: nw; categories: ["A", "B"] }
        CategoryAxis { id: neX; dimension: "x"; plotArea: ne; categories: ["A", "B"] }
        CategoryAxis { id: swX; dimension: "x"; plotArea: sw; categories: ["A", "B"] }
        CategoryAxis { id: seX; dimension: "x"; plotArea: se; categories: ["A", "B"] }
        ValueAxis { id: nwY; dimension: "y"; plotArea: nw }
        ValueAxis { id: neY; dimension: "y"; plotArea: ne }
        ValueAxis { id: swY; dimension: "y"; plotArea: sw }
        ValueAxis { id: seY; dimension: "y"; plotArea: se }
        BarSeries { name: "Upper left"; xAxis: nwX; yAxis: nwY; values: [1, 2] }
        BarSeries { name: "Upper right"; xAxis: neX; yAxis: neY; values: [3, 4] }
        BarSeries { name: "Lower left"; xAxis: swX; yAxis: swY; values: [5, 6] }
        BarSeries { name: "Lower right"; xAxis: seX; yAxis: seY; values: [7, 8] }
        """
      And 1 second passes
      And the Tab key is pressed
      When the Right key is pressed <right> times
      And the Down key is pressed <down> times
      And the Up key is pressed <up> times
      Then the tooltip reads:
        """
        <category>
        <series>
        """

      Examples:
        | right | down | up | category | series        |
        | 1     | 1    | 0  | A        | Lower left 5  |
        | 3     | 0    | 0  | A        | Upper right 3 |
        | 4     | 1    | 0  | B        | Lower right 8 |
        | 4     | 1    | 1  | B        | Upper right 4 |
        | 5     | 0    | 0  | A        | Lower left 5  |
        | 9     | 0    | 0  | B        | Lower right 8 |

    Scenario Outline: A plot area with nothing in it is passed over
      Given a chart of:
        """qml
        Tooltip {
            trigger: "axis"
        }
        PlotArea { id: first; bottom: "70%" }
        PlotArea { id: none; top: "40%"; bottom: "40%" }
        PlotArea { id: last; top: "70%" }
        CategoryAxis { id: firstX; dimension: "x"; plotArea: first; categories: ["A", "B"] }
        CategoryAxis { dimension: "x"; plotArea: none; categories: ["A", "B"] }
        CategoryAxis { id: lastX; dimension: "x"; plotArea: last; categories: ["A", "B"] }
        ValueAxis { id: firstY; dimension: "y"; plotArea: first }
        ValueAxis { dimension: "y"; plotArea: none }
        ValueAxis { id: lastY; dimension: "y"; plotArea: last }
        BarSeries { name: "First"; xAxis: firstX; yAxis: firstY; values: [1, 2] }
        BarSeries { name: "Last"; xAxis: lastX; yAxis: lastY; values: [3, 4] }
        """
      And 1 second passes
      And the Tab key is pressed
      When the Right key is pressed <right> times
      And the Down key is pressed <down> times
      Then the tooltip reads:
        """
        <category>
        Last <value>
        """

      Examples:
        | right | down | category | value |
        | 2     | 1    | B        | 4     |
        | 3     | 0    | A        | 3     |
