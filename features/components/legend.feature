# Sources:
#   https://echarts.apache.org/en/option.html#legend
#   https://echarts.apache.org/en/option.html#legend.selected
#   https://echarts.apache.org/en/api.html#events.legendselectchanged
#   https://echarts.apache.org/en/api.html#action.legend.legendToggleSelect

Feature: The legend names each series and switches it on and off
  A legend lists the series by name in their colours. Clicking a name hides that series, and
  clicking it again brings it back; the app is told each time.

  Scenario: The legend lists every series in order
    Given the demo "Line"
    And 1 second passes
    Then the chart describes "legend" as [{"name": "Visits", "selected": true}, {"name": "Sign-ups", "selected": true}]

  Scenario: Clicking a name hides its series
    Given the demo "Line"
    And 1 second passes
    When the legend item "Sign-ups" is clicked
    And 1 second passes
    Then the chart describes "legend.1.selected" as false
    And the chart shows 0 items of series 1
    And the chart shows 7 items of series 0

  Scenario: Clicking the name again brings the series back
    Given the demo "Line"
    And 1 second passes
    When the legend item "Sign-ups" is clicked
    And 1 second passes
    And the legend item "Sign-ups" is clicked
    And 1 second passes
    Then the chart describes "legend.1.selected" as true
    And the chart shows 7 items of series 1

  Scenario: The app is told which series the legend switched
    Given the demo "Line"
    And 1 second passes
    When the legend item "Visits" is clicked
    Then the last event is "legendToggled"
    And the last event has "name" "Visits"
    And the last event has "shown" false

  Scenario: A series the option starts unselected is hidden from the start
    Given the demo "Legend"
    And 1 second passes
    Then the chart describes "legend.2" as {"name": "Gamma", "selected": false}
    And the chart shows 0 items of series 2

  Scenario: The app can toggle a series as the legend would
    Given the demo "Line"
    And 1 second passes
    When the method "toggleLegend" of the chart is called with "Visits"
    And 1 second passes
    Then the method "hiddenSeries" of the chart answers ["Visits"]
    And the chart shows 0 items of series 0

  Scenario: A hidden series leaves the value axis to the others
    Given a chart of:
      """qml
      Legend {}
      CategoryAxis {
          categories: ["A", "B", "C"]
      }
      ValueAxis {}
      BarSeries {
          name: "Big"
          values: [100, 300, 200]
      }
      BarSeries {
          name: "Small"
          values: [10, 30, 20]
      }
      """
    And 1 second passes
    When the legend item "Big" is clicked
    And 1 second passes
    Then the chart describes "axes.1.ticks" as [0, 5, 10, 15, 20, 25, 30]

  Rule: What a click selects is the legend's to say
    # Sources:
    #   https://echarts.apache.org/en/option.html#legend.selectedMode

    Scenario: A single legend shows one name at a time
      Given a chart of:
        """qml
        Legend {
            selectedMode: "single"
        }
        CategoryAxis {
            categories: ["A", "B"]
        }
        ValueAxis {}
        LineSeries {
            name: "Tea"
            values: [1, 2]
        }
        LineSeries {
            name: "Coffee"
            values: [3, 4]
        }
        """
      And 1 second passes
      Then the chart describes "legend" as [{"name": "Tea", "selected": true}, {"name": "Coffee", "selected": false}]
      And the chart shows 0 items of series 1
      When the legend item "Coffee" is clicked
      And 1 second passes
      Then the chart describes "legend" as [{"name": "Tea", "selected": false}, {"name": "Coffee", "selected": true}]
      When the legend item "Coffee" is clicked
      And 1 second passes
      Then the chart describes "legend.1.selected" as true

    Scenario: A legend can be only a key
      Given a chart of:
        """qml
        Legend {
            selectedMode: "false"
        }
        CategoryAxis {
            categories: ["A", "B"]
        }
        ValueAxis {}
        LineSeries {
            name: "Tea"
            values: [1, 2]
        }
        """
      And 1 second passes
      When the legend item "Tea" is clicked
      And 1 second passes
      Then the chart describes "legend.0.selected" as true
      And the chart shows 2 items of series 0
