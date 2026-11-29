// A treemap of two levels: each rectangle as large as its value.
import Ljos.Charts

Demo {
    Tooltip {
        trigger: "item"
    }
    TreemapSeries {
        name: "Disk"
        breadcrumb: false
        root: [{ name: "nodeA", value: 10, children: [{ name: "nodeAa", value: 4 }, { name: "nodeAb", value: 6 }] }, { name: "nodeB", value: 20, children: [{ name: "nodeBa", value: 20, children: [{ name: "nodeBa1", value: 20 }] }] }, { name: "nodeC", value: 8 }]
    }
}
