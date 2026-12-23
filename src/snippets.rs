//! Built-in algorithm template snippets for fast problem solving.
//!
//! Snippets are grouped by common competitive programming / interview patterns
//! and can be inserted directly into the editor from the `Snippets` menu or
//! Command Palette (`Ctrl+Shift+P`).

/// A single insertable code template.
pub struct SnippetTemplate {
    pub name: &'static str,
    pub python: &'static str,
}

pub const SNIPPETS: &[SnippetTemplate] = &[
    SnippetTemplate {
        name: "Binary Search (Template)",
        python: r#"def binary_search(lo: int, hi: int, ok) -> int:
    while lo < hi:
        mid = (lo + hi) // 2
        if ok(mid):
            hi = mid
        else:
            lo = mid + 1
    return lo
"#,
    },
    SnippetTemplate {
        name: "BFS (4-Direction Grid)",
        python: r#"from collections import deque

def bfs(grid, sr: int, sc: int):
    rows, cols = len(grid), len(grid[0])
    q = deque([(sr, sc, 0)])
    seen = {(sr, sc)}
    while q:
        r, c, dist = q.popleft()
        for dr, dc in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            nr, nc = r + dr, c + dc
            if 0 <= nr < rows and 0 <= nc < cols and (nr, nc) not in seen:
                seen.add((nr, nc))
                q.append((nr, nc, dist + 1))
"#,
    },
    SnippetTemplate {
        name: "DFS / Backtracking",
        python: r#"def backtrack(start: int, path: list, res: list, nums: list) -> None:
    res.append(path[:])
    for i in range(start, len(nums)):
        path.append(nums[i])
        backtrack(i + 1, path, res, nums)
        path.pop()
"#,
    },
    SnippetTemplate {
        name: "Sliding Window (Variable)",
        python: r#"from collections import defaultdict

def sliding_window(s: str) -> int:
    count = defaultdict(int)
    left = 0
    best = 0
    for right, ch in enumerate(s):
        count[ch] += 1
        while False:  # replace with invalid-window condition
            count[s[left]] -= 1
            left += 1
        best = max(best, right - left + 1)
    return best
"#,
    },
    SnippetTemplate {
        name: "Union-Find (Disjoint Set)",
        python: r#"class UnionFind:
    def __init__(self, n: int):
        self.parent = list(range(n))
        self.rank = [0] * n

    def find(self, x: int) -> int:
        while self.parent[x] != x:
            self.parent[x] = self.parent[self.parent[x]]
            x = self.parent[x]
        return x

    def union(self, a: int, b: int) -> bool:
        ra, rb = self.find(a), self.find(b)
        if ra == rb:
            return False
        if self.rank[ra] < self.rank[rb]:
            ra, rb = rb, ra
        self.parent[rb] = ra
        if self.rank[ra] == self.rank[rb]:
            self.rank[ra] += 1
        return True
"#,
    },
    SnippetTemplate {
        name: "Dijkstra (Shortest Path)",
        python: r#"import heapq

def dijkstra(n: int, adj: dict, src: int) -> list:
    dist = [float("inf")] * n
    dist[src] = 0
    pq = [(0, src)]
    while pq:
        d, u = heapq.heappop(pq)
        if d > dist[u]:
            continue
        for v, w in adj[u]:
            nd = d + w
            if nd < dist[v]:
                dist[v] = nd
                heapq.heappush(pq, (nd, v))
    return dist
"#,
    },
    SnippetTemplate {
        name: "Trie (Prefix Tree)",
        python: r#"class TrieNode:
    def __init__(self):
        self.children = {}
        self.end = False

class Trie:
    def __init__(self):
        self.root = TrieNode()

    def insert(self, word: str) -> None:
        node = self.root
        for ch in word:
            node = node.children.setdefault(ch, TrieNode())
        node.end = True

    def search(self, word: str) -> bool:
        node = self.root
        for ch in word:
            if ch not in node.children:
                return False
            node = node.children[ch]
        return node.end
"#,
    },
    SnippetTemplate {
        name: "DP (Top-Down Memoized)",
        python: r#"from functools import lru_cache

@lru_cache(maxsize=None)
def dp(i: int) -> int:
    if i <= 0:
        return 0
    return dp(i - 1)
"#,
    },
];
