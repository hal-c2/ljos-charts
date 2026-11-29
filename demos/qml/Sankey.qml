// ECharts example sankey-simple: six nodes, flows between them.
import Ljos.Charts

Demo {
    Tooltip {
        trigger: "item"
    }
    SankeySeries {
        emphasisFocus: "adjacency"
        nodes: [{ name: "a" }, { name: "b" }, { name: "a1" }, { name: "a2" }, { name: "b1" }, { name: "c" }]
        links: [{ value: 5, source: "a", target: "a1" }, { value: 3, source: "a", target: "a2" }, { value: 8, source: "b", target: "b1" }, { value: 3, source: "a", target: "b1" }, { value: 1, source: "b1", target: "a1" }, { value: 2, source: "b1", target: "c" }]
    }
}
