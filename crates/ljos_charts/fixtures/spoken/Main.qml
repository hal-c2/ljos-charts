// A chart in a view it can be scrolled out of, for the tests of src/access.rs.
import QtQuick
import Ljos.Charts

Item {
    id: root
    width: 640
    height: 400

    property alias chart: chart
    property real sold: 5
    property alias scrolled: view.contentY

    Flickable {
        id: view
        anchors.fill: parent
        contentHeight: 2000
        clip: true

        Chart {
            id: chart
            width: 640
            height: 400

            CategoryAxis {
                categories: ["Mon", "Tue"]
            }
            ValueAxis {}
            LineSeries {
                values: [3, root.sold]
            }
        }
    }
}
