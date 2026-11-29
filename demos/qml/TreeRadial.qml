// The same tree round a circle: the root in the middle, each level a ring
// further out, the labels turned along their rays. A click on a node
// folds or unfolds it.
import Ljos.Charts

Demo {
    Tooltip {
        trigger: "item"
    }
    TreeSeries {
        layout: "radial"
        initialTreeDepth: 2
        symbolSize: 7
        root: [{ name: "flare", children: [{ name: "analytics", children: [{ name: "cluster", children: [{ name: "AgglomerativeCluster", value: 3938 }, { name: "CommunityStructure", value: 3812 }] }, { name: "graph", value: 3416 }, { name: "optimization", value: 7074 }] }, { name: "animate", children: [{ name: "Easing", value: 17010 }, { name: "Tween", value: 6006 }] }, { name: "data", children: [{ name: "DataField", value: 1759 }, { name: "DataSet", value: 586 }] }, { name: "display", value: 3000 }] }]
    }
}
