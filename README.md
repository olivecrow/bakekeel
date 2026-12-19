# BakeKeel

**Design only · Private · MIT**

BakeKeel is a proposed texture baker for transferring detail from high-resolution models to game meshes. A finished door should keep the same surface detail whether it is baked in isolation or as part of a street.

The first design case is a moving handle. Its metal detail stays the same while the shadow on the door moves. The baker should reuse the handle’s local maps, clear the old occlusion and compute the new one. That result must agree with a clean full bake.

[Read the design and acceptance criteria](PLAN.md)

This repository contains two documents. There is no executable, installation procedure or published package. All filenames and behaviors in the plan are proposals.

## License

MIT License

Copyright (c) 2026 olivecrow

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
