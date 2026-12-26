def tag(name, *children, **attrs):
    a = "".join(f' {k}="{v}"' for k, v in attrs.items())
    return f"<{name}{a}>{''.join(children)}</{name}>"
print(tag("p", tag("b", "hi"), id="x", lang="en"))
