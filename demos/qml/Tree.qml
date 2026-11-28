// A small tree, left to right, two levels open.
Demo {
    option: ({
        tooltip: { trigger: "item" },
        series: [{
            type: "tree",
            top: "5%", left: "12%", bottom: "5%", right: "20%",
            symbolSize: 7,
            initialTreeDepth: 2,
            data: [{
                name: "flare",
                children: [
                    { name: "analytics", children: [
                        { name: "cluster", children: [
                            { name: "AgglomerativeCluster", value: 3938 },
                            { name: "CommunityStructure", value: 3812 }
                        ] },
                        { name: "graph", value: 3416 },
                        { name: "optimization", value: 7074 }
                    ] },
                    { name: "animate", children: [
                        { name: "Easing", value: 17010 },
                        { name: "Tween", value: 6006 }
                    ] },
                    { name: "data", children: [
                        { name: "DataField", value: 1759 },
                        { name: "DataSet", value: 586 }
                    ] },
                    { name: "display", value: 3000 }
                ]
            }]
        }]
    })
}
