import java.util.*;
import java.util.stream.*;
/** Union-find with its parents from a range, from a loop and from a function. */
public class ParentsAreIndices {
    static class A { int[] parent; A(int n) { parent = IntStream.range(0, n).toArray(); }
        int find(int x) { while (parent[x] != x) { parent[x] = parent[parent[x]]; x = parent[x]; } return x; }
        void union(int a, int b) { parent[find(a)] = find(b); } }
    static class B { int[] parent = new int[5]; B() { for (int i = 0; i < 5; i++) parent[i] = i; }
        int find(int x) { while (parent[x] != x) { parent[x] = parent[parent[x]]; x = parent[x]; } return x; }
        void union(int a, int b) { parent[find(a)] = find(b); } }
    static class C { int[] parent = new int[5]; C() { Arrays.setAll(parent, i -> i); }
        int find(int x) { return parent[x] == x ? x : (parent[x] = find(parent[x])); }
        void union(int a, int b) { parent[find(a)] = find(b); } }
    public static void main(String[] args) {
        A a = new A(5); B b = new B(); C c = new C();
        a.union(1, 2); b.union(1, 2); c.union(1, 2); a.union(3, 1); b.union(3, 1); c.union(3, 1);
        System.out.println(a.find(3) + " " + b.find(3) + " " + c.find(3));
    }
}
