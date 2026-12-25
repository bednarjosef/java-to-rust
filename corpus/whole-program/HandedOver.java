import java.util.*;
public class HandedOver {
  record Ability(String name, List<String> odd) {
    Ability { odd = odd == null ? List.of() : List.copyOf(odd); }
  }
  record Area(int radius, List<String> odd) {
    Area { odd = odd == null ? List.of() : List.copyOf(odd); }
    Area wider(int by) { return new Area(radius + by, odd); }
    Area with(List<String> odd) { return new Area(radius, odd); }
  }
  static List<String> oddOf(Map<String, Integer> row) {
    List<String> out = new ArrayList<>();
    for (String k : new TreeMap<>(row).keySet()) if (row.get(k) > 2) out.add(k);
    return out;
  }
  static void more(List<String> odd, int n) { if (n > 1) odd.add("more"); }
  static Ability ability(String name, Map<String, Integer> row) {
    List<String> odd = oddOf(row);
    more(odd, row.size());
    if (row.containsKey("x")) odd.add("x again");
    return new Ability(name, odd);
  }
  static List<String> withUnread(List<String> listed, Map<String, Integer> row) {
    if (row.isEmpty()) return listed;
    List<String> all = new ArrayList<>(listed); all.addAll(new TreeSet<>(row.keySet())); return all;
  }
  static final class Route {
    final List<Integer> stops; int at;
    Route(List<Integer> stops) { this.stops = new ArrayList<>(stops); }
    int next() { stops.add(at); return stops.get(at++); }
  }
  static Area area(int r, Map<String, Integer> row, Area base) {
    List<String> odd = new ArrayList<>(base == null ? List.of() : base.odd());
    more(odd, r);
    return new Area(r, withUnread(odd, row));
  }
  public static void main(String[] args) {
    Ability a = ability("a", Map.of("x", 3, "y", 1)), b = ability("a", Map.of("x", 5, "z", 2)), c = ability("c", Map.of("q", 9));
    System.out.println(a + " " + Objects.equals(a, b) + " " + Objects.equals(a, c));
    Area p = area(1, Map.of(), null), q = area(2, Map.of(), p);
    System.out.println(p + " " + q + " " + p.equals(q));
      Area w = q.wider(5).with(List.of("new")).wider(1); System.out.println(w + " " + area(3, Map.of("k", 1), w));
    List<Integer> stops = new ArrayList<>(List.of(4, 5)); Route one = new Route(stops); stops.add(9); Route two = new Route(stops);
    System.out.println(one.next() + one.next() + one.next() + " " + two.next() + one.stops + two.stops + stops);
  }
}
