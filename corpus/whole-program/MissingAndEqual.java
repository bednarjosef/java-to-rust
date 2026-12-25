import java.util.*;

/** Objects compared by what is in them, where they can be missing. */
public class MissingAndEqual {
    static final class Owner { int seen; }
    record Skill(String name, int power, Owner by) {}
    static final class Unit {
        Skill skill;
        Unit(Skill s) { skill = s; }
        void note() { if (skill != null) skill.by().seen++; }
    }
    static String compare(Unit a, Unit b) {
        if (!Objects.equals(a.skill, b.skill)) return "another skill";
        return "the same skill";
    }
    public static void main(String[] args) {
        Owner o = new Owner();
        List<Skill> skills = new ArrayList<>();
        for (int i = 0; i < 3; i++) skills.add(new Skill("s" + (i % 2), 5, o));
        Unit a = new Unit(skills.get(0)), b = new Unit(skills.get(2)), c = new Unit(null), d = new Unit(skills.get(1));
        for (Unit u : List.of(a, b, c, d)) u.note();
        System.out.println(compare(a, b) + ", " + compare(a, c) + ", " + compare(c, new Unit(null)) + ", " + compare(a, d) + " " + o.seen);
        System.out.println(skills.get(0).equals(skills.get(2)) + " " + skills.size() + " " + a.skill.by().seen);
    }
}
