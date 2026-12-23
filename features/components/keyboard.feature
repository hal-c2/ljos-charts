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
