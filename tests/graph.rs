use atto_dst::{actors::Event, checkpoint::ScalarWorld,
    graph::{Graph, GraphCut, Invalid, Node, MAX_EDGES, MAX_NODES},
    lifecycle::{ActorKey, StopKind}};

const KEY: ActorKey = ActorKey {slot: 1, generation: 0};
fn fixture() -> Graph {
    Graph {owner: KEY, cursor: 3, root: 1, nodes: vec![
        Node {value: i64::MIN, edges: vec![1,0]},
        Node {value: i64::MAX, edges: vec![0,0]},
    ]}
}

#[test]
fn alias_cycle_and_isolation() {
    let mut world = ScalarWorld::<1>::new(2,3,6,123,20).unwrap();
    let a = world.actors.register(1,9).unwrap();
    let b = world.actors.register(2,9).unwrap();
    let mut graphs = [fixture(),fixture()];
    graphs[1].owner = b;
    world.actors.send(a,(4,19)).unwrap();
    world.timers.schedule_at(7,(b,4,42)).unwrap();
    let cut = GraphCut::capture(&world,&[(a,3),(b,3)],&graphs).unwrap();
    drop(world);
    drop(graphs);
    let (mut first, mut x) = cut.restore().unwrap();
    let (mut second, y) = cut.restore().unwrap();
    let Some(Event::Data {recipient,envelope}) = first.actors.next(&mut first.session).unwrap()
        else {panic!("missing DATA")};
    assert_eq!(recipient,a);
    assert_eq!(envelope.payload.0,x[0].cursor+1);
    let left = x[0].nodes[1].edges[0] as usize;
    let right = x[0].nodes[1].edges[1] as usize;
    x[0].nodes[left].value = envelope.payload.1 as i64;
    assert_eq!(x[0].nodes[right].value,19);
    assert_eq!(x[0].nodes[left].edges,[1,0]);
    assert_eq!(x[1].nodes[0].value,i64::MIN);
    assert_eq!(y[0],fixture());
    assert_eq!(second.actors.pending_data(),1);
    second.actors.next(&mut second.session).unwrap();
    assert_eq!(first.timers.pop_next(&mut first.session).unwrap(),
               second.timers.pop_next(&mut second.session).unwrap());
    assert_eq!(first.timers.now(),7);
    assert_eq!(first.session.finish(),second.session.finish());
    assert_eq!(cut.restore().unwrap().1[0],fixture());
}

#[test]
fn all_three_node_binary_graphs() {
    let mut valid = 0;
    for mut code in 0..729 {
        let mut nodes=Vec::new();
        for value in 0..3 {
            nodes.push(Node {value, edges:vec![code%3,code/3%3]});
            code/=9;
        }
        // Independent transitive closure from the root.
        let mut reached = [true,false,false];
        for _ in 0..3 {
            for i in 0..3 {
                if reached[i] {
                    for &id in &nodes[i].edges { reached[id as usize]=true; }
                }
            }
        }
        let g=Graph{owner:KEY,cursor:3,root:0,nodes};
        if reached.contains(&false) {
            assert_eq!(g.encode(),Err(Invalid::Unreachable));
        } else {
            valid+=1;
            let bytes=g.encode().unwrap();
            assert_eq!(Graph::decode(&bytes,KEY,3).unwrap(),g);
        }
    }
    assert_eq!(valid,432);
}

#[test]
fn reject_bad_images() {
    let bytes=fixture().encode().unwrap();
    for n in 0..bytes.len() { assert!(Graph::decode(&bytes[..n],KEY,3).is_err()); }
    for offset in [0,4,12,20,28,32,44,48,52,64,68,72] {
        let mut bad=bytes.clone();
        bad[offset..offset+4].fill(255);
        assert!(Graph::decode(&bad,KEY,3).is_err());
    }
    let mut hidden=bytes.clone();
    hidden[68..72].copy_from_slice(&1u32.to_le_bytes());
    hidden[72..76].copy_from_slice(&1u32.to_le_bytes());
    assert_eq!(Graph::decode(&hidden,KEY,3),Err(Invalid::Unreachable));
    let mut trailing=bytes;
    trailing.push(0);
    assert_eq!(Graph::decode(&trailing,KEY,3),Err(Invalid::Format));
}

#[test]
fn stale_stopped_and_duplicate_owners() {
    let mut w=ScalarWorld::<0>::new(1,1,1,0,5).unwrap();
    w.actors.register(1,9).unwrap();
    assert!(matches!(GraphCut::capture(&w,&[(KEY,3),(KEY,3)],&[fixture(),fixture()]),Err(Invalid::Duplicate)));
    w.actors.stop(KEY,StopKind::Cancelled).unwrap();
    assert!(matches!(GraphCut::capture(&w,&[(KEY,3)],&[fixture()]),Err(Invalid::Identity)));
    w.actors.next(&mut w.session).unwrap();
    w.actors.restart(KEY).unwrap();
    assert!(matches!(GraphCut::capture(&w,&[(KEY,3)],&[fixture()]),Err(Invalid::Identity)));
}

#[test]
fn deep_graph_is_iterative_and_bounded() {
    let mut g=Graph{owner:KEY,cursor:0,root:0,nodes:(0..MAX_NODES).map(|i|
        Node{value:i as i64,edges:vec![((i+1)%MAX_NODES) as u32;4]}).collect()};
    let bytes=g.encode().unwrap();
    assert_eq!(bytes.len(),36+12*MAX_NODES+4*MAX_EDGES);
    assert_eq!(Graph::decode(&bytes,KEY,0).unwrap(),g);
    g.nodes[0].edges.push(0);
    assert_eq!(g.encode(),Err(Invalid::Limit));
    g.nodes.push(Node{value:0,edges:vec![]});
    assert_eq!(g.encode(),Err(Invalid::Limit));
}

#[test]
fn manifest_and_aggregate_budget() {
    let mut w=ScalarWorld::<0>::new(66,1,66,0,5).unwrap();
    let mut owners=vec![];
    let mut graphs=vec![];
    for slot in 1..=66 {
        let owner=w.actors.register(slot,9).unwrap();
        owners.push((owner,3));
        graphs.push(Graph{owner,cursor:3,root:0,
            nodes:vec![Node{value:0,edges:vec![0;MAX_EDGES]}]});
    }
    assert!(matches!(GraphCut::capture(&w,&owners,&graphs[..65]),Err(Invalid::Identity)));
    assert!(matches!(GraphCut::capture(&w,&[(KEY,4)],&graphs[..1]),Err(Invalid::Identity)));
    assert!(matches!(GraphCut::capture(&w,&owners,&graphs),Err(Invalid::Limit)));
    assert!(GraphCut::capture(&w,&owners[..63],&graphs[..63]).is_ok());
}
