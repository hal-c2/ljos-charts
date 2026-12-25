# Sources:
#   https://echarts.apache.org/en/option.html#series-sunburst

Feature: A sunburst gives each depth a ring
  A node's sector is as wide as its share of its parent's; children sit in the ring outside.

  Background:
    Given the demo "Sunburst" in the light palette
    And 1 second passes

  Scenario: Every node is an item
    Then the chart shows 13 items

  Scenario: The first ring splits the circle by value
    Then the chart describes "items.0.name" as "Grandpa"

  Scenario: The pointer on a sector tells its value
    When the pointer rests on item 0 of series 0
    Then the tooltip reads:
      """
      Grandpa 25
      """

  Rule: A click goes into a sector, and one in the middle comes back
    # Sources:
    #   https://echarts.apache.org/en/option.html#series-sunburst.nodeClick

    Scenario: The sector clicked has the circle to itself
      When item 0 of series 0 is clicked
      And 1 second passes
      Then the events told are:
        | type      | name    |
        | hovered   | Grandpa |
        | navigated |         |
        | clicked   | Grandpa |
      And the chart shows 9 items
      And the chart describes "items.0" as {"name": "Grandpa", "shape": {"startAngle": -90, "endAngle": 270}}

    Scenario: The middle goes back up
      Given a chart of:
        """qml
        SunburstSeries {
            name: "All"
            root: [
                { name: "a", children: [{ name: "a1", value: 3 }, { name: "a2", value: 1 }] },
                { name: "b", value: 4 }
            ]
        }
        """
      And 1 second passes
      When item 0 of series 0 is clicked
      And 1 second passes
      Then the chart shows 3 items
      And the chart describes "breadcrumbs" as [{"name": "All"}]
      When the breadcrumb item "All" of series 0 is clicked
      And 1 second passes
      Then the last event has "action" "rootToNode"
      And the last event has "path" ""
      And the chart shows 4 items

    Scenario: A sunburst can leave a click alone
      Given a chart of:
        """qml
        SunburstSeries {
            nodeClick: "false"
            root: [
                { name: "a", children: [{ name: "a1", value: 3 }] },
                { name: "b", value: 4 }
            ]
        }
        """
      And 1 second passes
      When item 0 of series 0 is clicked
      And 1 second passes
      Then the chart shows 3 items
