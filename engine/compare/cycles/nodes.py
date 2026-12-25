"""Building Blender shader nodes with little noise.

A value is a number, a color, a vector, or the output socket of a node.
"""


def is_socket(value):
    return hasattr(value, "node")


class Nodes:
    """Adds nodes to one node tree and connects them."""

    def __init__(self, tree):
        self.tree = tree

    def add(self, kind, **settings):
        node = self.tree.nodes.new(f"ShaderNode{kind}")
        for name, value in settings.items():
            setattr(node, name, value)
        return node

    def put(self, value, socket):
        if is_socket(value):
            self.tree.links.new(value, socket)
        elif isinstance(value, (int, float)):
            socket.default_value = value
        else:
            wanted = len(socket.default_value)
            socket.default_value = (*value, 1.0)[:wanted]

    def math(self, operation, first, second=None):
        node = self.add("Math", operation=operation)
        self.put(first, node.inputs[0])
        if second is not None:
            self.put(second, node.inputs[1])
        return node.outputs[0]

    def vector(self, operation, *values):
        """A step on colors or vectors. Plain numbers count for every channel."""
        node = self.add("VectorMath", operation=operation)
        for value, socket in zip(values, node.inputs):
            self.put((value,) * 3 if isinstance(value, (int, float)) else value, socket)
        return node.outputs["Value" if operation == "DOT_PRODUCT" else "Vector"]

    def scaled(self, color, weight):
        if is_socket(color) or is_socket(weight):
            return self.vector("MULTIPLY", color, self.join(weight, weight, weight) if is_socket(weight) else weight)
        return tuple(channel * weight for channel in color)

    def mixed(self, amount, under, over):
        """`over` where `amount` is 1, `under` where it is 0. Both are colors."""
        if is_socket(amount):
            return self.vector("ADD", self.scaled(under, self.math("SUBTRACT", 1.0, amount)), self.scaled(over, amount))
        if amount == 1:
            return over
        if is_socket(under) or is_socket(over):
            return self.vector("ADD", self.scaled(under, 1 - amount), self.scaled(over, amount))
        return tuple(u + (o - u) * amount for u, o in zip(under, over))

    def part(self, value, index):
        """One of three numbers."""
        if not is_socket(value):
            return value[index]
        parts = self.add("SeparateXYZ")
        self.put(value, parts.inputs[0])
        return parts.outputs[index]

    def join(self, *channels):
        node = self.add("CombineXYZ")
        for value, socket in zip(channels, node.inputs):
            self.put(value, socket)
        return node.outputs[0]

    def blend(self, amount, under, over):
        """`over` where `amount` is 1, `under` where it is 0. Both are surfaces."""
        node = self.add("MixShader")
        self.put(amount, node.inputs[0])
        self.put(under, node.inputs[1])
        self.put(over, node.inputs[2])
        return node.outputs[0]

    def finish(self, surface, volume=None):
        """Make this the surface of the material. Anything that was connected before is replaced."""
        output = next((n for n in self.tree.nodes if n.type == "OUTPUT_MATERIAL"), None) or self.add("OutputMaterial")
        for value, name in ((surface, "Surface"), (volume, "Volume")):
            for link in list(output.inputs[name].links):
                self.tree.links.remove(link)
            if value is not None:
                self.put(value, output.inputs[name])
