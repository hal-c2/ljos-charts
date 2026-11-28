// A treemap of two levels: each rectangle as large as its value.
Demo {
    option: ({
        tooltip: { trigger: "item" },
        series: [{
            type: "treemap",
            name: "Disk",
            breadcrumb: { show: false },
            data: [
                { name: "nodeA", value: 10, children: [
                    { name: "nodeAa", value: 4 },
                    { name: "nodeAb", value: 6 }
                ] },
                { name: "nodeB", value: 20, children: [
                    { name: "nodeBa", value: 20, children: [
                        { name: "nodeBa1", value: 20 }
                    ] }
                ] },
                { name: "nodeC", value: 8 }
            ]
        }]
    })
}
