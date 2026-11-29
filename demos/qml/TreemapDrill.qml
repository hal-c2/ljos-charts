// A treemap shown a level at a time: a click on a rectangle drills into
// it, and the breadcrumb below goes back up.
import Ljos.Charts

Demo {
    Tooltip {
        trigger: "item"
    }
    TreemapSeries {
        name: "Disk"
        leafDepth: 1
        root: [{ name: "nodeA", value: 10, children: [{ name: "nodeAa", value: 4 }, { name: "nodeAb", value: 6 }] }, { name: "nodeB", value: 20, children: [{ name: "nodeBa", value: 12, children: [{ name: "nodeBa1", value: 12 }] }, { name: "nodeBb", value: 8 }] }, { name: "nodeC", value: 8 }]
    }
}
