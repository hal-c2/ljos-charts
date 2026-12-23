// A chart that tells a screen reader what it shows in the app's own words,
// in place of the description it makes from its values.
import QtQuick
import Ljos.Charts

Rectangle {
    id: root
    width: 640
    height: 400

    property alias chart: chart
    property int last: 9

    Chart {
        id: chart
        anchors.fill: parent
        activeFocusOnTab: true
        Accessible.name: "Sales this week"
        Accessible.description: "Sales rose from 3 on Monday to " + root.last + " on Wednesday."

        CategoryAxis {
            categories: ["Mon", "Tue", "Wed"]
        }
        ValueAxis {}
        BarSeries {
            name: "Sales"
            values: [3, 5, root.last]
        }
    }
}
