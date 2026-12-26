import java.util.*;
/** Fields that get their value when somebody asks for it first. */
public class MadeWhenAskedFor {
    static class Lazy { private Map<String, Integer> all; private String text; int made;
      Map<String, Integer> all() { if (all == null) { all = new TreeMap<>(); made++; } return all; }
      String text() { if (text == null) text = "t" + made; return text; } 
      List<Integer> kept; int size() { if (kept == null) { kept = new ArrayList<>(); kept.add(made); } return kept.size(); } }
    public static void main(String[] args) {
        Lazy l = new Lazy();
        l.all().put("x", 1);
        l.all().put("y", 2);
        System.out.println(l.all() + l.text() + l.text().length() + l.size() + l.size() + l.kept);
    }
}
