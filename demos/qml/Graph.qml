// ECharts example graph-simple: four nodes placed by hand, with edges.
import Ljos.Charts

Demo {
    Tooltip {}
    GraphSeries {
        labelVisible: true
        layout: "none"
        symbolSize: 50
        roam: false
        edgeSymbols: ["circle", "arrow"]
        edgeSymbolSize: [4, 10]
        edgeLabelSize: 20
        lineWidth: 2
        lineOpacity: 0.9
        curveness: 0
        nodes: [{ name: "Node 1", x: 300, y: 300 }, { name: "Node 2", x: 800, y: 300 }, { name: "Node 3", x: 550, y: 100 }, { name: "Node 4", x: 550, y: 500 }]
        links: [{ lineStyle: { curveness: 0.2, width: 5 }, source: 0, target: 1 }, { lineStyle: { curveness: 0.2 }, source: "Node 2", target: "Node 1" }, { source: "Node 1", target: "Node 3" }, { source: "Node 2", target: "Node 3" }, { source: "Node 2", target: "Node 4" }, { source: "Node 1", target: "Node 4" }]
    }
}
