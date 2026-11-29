# Sources:
#   https://echarts.apache.org/en/option.html#series-tree

Feature: A tree lays its nodes out tidily
  Nodes of one depth line up; siblings keep apart and parents sit between their children. Nodes
  deeper than initialTreeDepth start folded; the data sits under a root of the series' own, so
  with the default 2 the first two levels of the data are open.

  Background:
    Given the demo "Tree" in the light palette
    And 1 second passes

  Scenario: Only the open levels show
    Then the chart shows 12 items

  Scenario: The root is at the left and its children to its right
    Then the chart describes "items.0.name" as "flare"

  Scenario: The pointer on a leaf tells its value
    When the pointer rests on item 11 of series 0
    Then the tooltip reads:
      """
      display 3,000
      """

  Scenario: A click on a folded node unfolds it
    # https://echarts.apache.org/en/option.html#series-tree.expandAndCollapse
    When item 2 of series 0 is clicked
    And 1 second passes
    Then the chart shows 14 items
    And the events told are:
      | type      | action | path | name    |
      | hovered   |        |      | cluster |
      | navigated | toggle | 0/0  |         |
      | clicked   |        |      | cluster |

  Scenario: A second click folds it again
    When item 2 of series 0 is clicked
    And 1 second passes
    And item 2 of series 0 is clicked
    And 1 second passes
    Then the chart shows 12 items
    And the chart describes "views.0.toggled" as []

  Rule: A radial tree puts its root in the middle and each level on a ring further out
    # https://echarts.apache.org/en/option.html#series-tree.layout

    Background:
      Given the demo "TreeRadial" in the light palette
      And 1 second passes

    Scenario: The root is in the middle of the box
      Then the chart describes "items.0.shape.cx" as 320
      And the chart describes "items.0.shape.cy" as 200

    Scenario: A node folds on a ring too
      When item 2 of series 0 is clicked
      And 1 second passes
      Then the chart shows 14 items
