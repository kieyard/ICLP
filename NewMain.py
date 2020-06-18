from tkinter import *
from tkinter.filedialog import asksaveasfilename
from tkinter.filedialog import askopenfilename

class start(object):


#setting initial values
	DEFAULT_MATERIAL = 'Poly'
	DEFAULT_GRID_SIZE = 20.0
	DEFAULT_CANVAS_WIDTH = 1920
	DEFAULT_CANVAS_HEIGHT = 1080

	MATERIALS = {
	'Poly' : 'red',
	'Metal 1' : 'blue',
	'Contact':  'black',
	'P-substrate':  'lightYellow',
	'n-Well' : 'lightGreen',
	'n+' : 'green',
	'p+' : 'yellow'
	}

#setting up buttons, frames, menus and canvas
	def __init__(self):
		self.root = Tk()
		self.root.title('Intergrated Circuit Layout Program')
#config settigs for grid to scale when window scales
		for x in range(4):
			Grid.columnconfigure(self.root, x, weight = 1)
		for y in range(1, 3):
			Grid.rowconfigure(self.root, y, weight = 1)	
		Grid.columnconfigure(self.root, 1, weight = 15)
		
		self.button_frame = Frame(self.root)
		self.button_frame.grid(row = 0, column = 0, columnspan = 4, sticky = N+E+S+W)

		for x in range(7):
			Grid.columnconfigure(self.button_frame, x, weight =1)
			

		self.select_button = Button(self.button_frame, text = 'select', command = self.use_select)
		self.select_button.grid(row=0, column=0, sticky = N+E+S+W)

		self.box_select_button = Button(self.button_frame, text = 'box select', command = self.use_box_select)
		self.box_select_button.grid(row=0, column=1, sticky = N+E+S+W)

		self.rect_button = Button(self.button_frame, text = 'rect', command = self.use_rect)
		self.rect_button.grid(row=0, column=2, sticky = N+E+S+W)

		self.ruler_button = Button(self.button_frame, text = 'ruler', command = self.use_ruler)
		self.ruler_button.grid(row=0, column = 3, sticky = N+E+S+W)

		self.move_button = Button(self.button_frame, text = 'move', command = self.use_move)
		self.move_button.grid(row=0, column=4, sticky = N+E+S+W)

		self.group_button = Button(self.button_frame, text = 'group', command = self.group)
		self.group_button.grid(row=0, column=5, sticky = N+E+S+W)

		self.snap_to_grid_button = Button(self.button_frame, text = 'snap to grid', command = self.snap_to_grid)
		self.snap_to_grid_button.grid(row=0, column=6, sticky = N+E+S+W)

		self.material_frame = LabelFrame(self.root, bg = 'darkgray', width = 150, height = 300, text = 'Materials')
		self.material_frame.grid(row = 1, column = 0, sticky = N+E+S+W)
		self.material_frame.grid_propagate(False)
		self.material_frame.rowconfigure(0, weight = 1)
		self.material_frame.columnconfigure(0, weight = 1)

		self.material_scrollbar = Scrollbar(self.material_frame)
		self.material_scrollbar.grid(row =0, column =1, sticky = N+S)

		self.material_list = Listbox(self.material_frame, yscrollcommand = self.material_scrollbar.set)
		self.material_list.insert(END, 'Poly')
		self.material_list.insert(END, 'Metal 1')
		self.material_list.insert(END, 'Contact')
		self.material_list.insert(END, 'P-substrate')
		self.material_list.insert(END, 'n-Well')
		self.material_list.insert(END, 'n+')
		self.material_list.insert(END, 'p+')


		self.material_list.bind('<<ListboxSelect>>', self.select_material)
		self.material_list.grid(row = 0, column = 0, sticky = N+E+S+W)
		self.material_list.grid_propagate(False)
		self.material_scrollbar.config(command = self.material_list.yview)

		self.instance_frame = LabelFrame(self.root, bg = 'darkgray', width = 150, height = 300, text = 'Instance')
		self.instance_frame.grid(row = 2, column = 0, sticky = N+E+S+W)
		self.instance_frame.grid_propagate(False)
		self.instance_frame.grid_columnconfigure(0, weight = 1)

		self.layer_frame = LabelFrame(self.root, bg = 'darkgray', width = 100, height = 600, text = 'Groups')
		self.layer_frame.grid(row=1, rowspan = 2, column = 2, sticky = N+E+S+W)
		self.layer_frame.grid_propagate(False)
		self.layer_frame.grid_columnconfigure(0, weight = 1)

		self.layer_lock_frame = LabelFrame(self.root, bg = 'darkgray', width = 50, height = 600, text = 'Lock')
		self.layer_lock_frame.grid(row=1, rowspan = 2, column = 3, sticky = N+E+S+W)
		self.layer_lock_frame.grid_propagate(0)
		self.layer_lock_frame.grid_columnconfigure(0, weight = 1)

		self.c_frame = Frame(self.root, width = 600, height = 600)		
		self.c_frame.grid(row =1, rowspan = 2, column = 1, sticky = N+E+S+W)
		self.c_frame.pack_propagate(0)

		self.c = Canvas(self.c_frame, bg='white', cursor='cross', scrollregion=(0,0,self.DEFAULT_CANVAS_WIDTH,self.DEFAULT_CANVAS_HEIGHT))
		
		hbar=Scrollbar(self.c_frame,orient=HORIZONTAL)
		hbar.pack(side=BOTTOM,fill=X)
		hbar.config(command=self.c.xview)

		vbar=Scrollbar(self.c_frame,orient=VERTICAL)
		vbar.pack(side=RIGHT,fill=Y)
		vbar.config(command=self.c.yview)

		self.c.config(xscrollcommand=hbar.set, yscrollcommand=vbar.set)
		self.c.pack(side=LEFT,expand=True,fill=BOTH)

		self.root_menu = Menu(self.root)
		self.root.config(menu = self.root_menu)

		self.file_menu = Menu(self.root_menu)
		self.root_menu.add_cascade(label = 'file', menu = self.file_menu)
		self.file_menu.add_command(label = 'new', command = self.new_file)
		self.file_menu.add_command(label = 'save', command = self.save_file)
		self.file_menu.add_command(label = 'open', command = self.open_file)
		self.file_menu.add_command(label = 'import', command = self.import_file)


		self.settings_menu = Menu(self.root_menu) 
		self.root_menu.add_cascade(label = 'settings', menu = self.settings_menu)
		self.settings_menu.add_command(label = 'canvas settings', command = self.resize_canvas_menu)

		self.setup()
		self.root.mainloop()


	def select_material(self,event):
		widget = event.widget
		selection = int(widget.curselection()[0])
		value = widget.get(selection)
		self.material = value

	def set_color(self, value = ''):
		if value != '':
			return (self.MATERIALS[value])


#setting bool values and key bindings 
	def setup(self):
		self.start_x = None
		self.start_y = None
		self.material = self.DEFAULT_MATERIAL
		self.select_on = False
		self.box_select_on = False
		self.rect_on = False
		self.ruler_on = False
		self.move_on = False
		self.snap_to_grid_on = False
		self.active_button = self.select_button
		self.c.bind('<Button-1>', self.click)
		self.c.bind('<B1-Motion>', self.motion)
		self.c.bind('<ButtonRelease-1>',self.release)
		self.root.bind('<Delete>', self.delete_selected)
		self.c.bind('<Control-MouseWheel>', self.zoom)
		self.activate_button(self.rect_button, rect_mode = True)
		self.scale = 1
		self.create_grid()
		self.group_window = None
		self.list_of_groups = []
		self.list_of_instances = []
		

#key binded functions (mouse click, mouse move, mouse release and delete key)
	def click(self, event):
		if self.select_on:
			self.select(self.c.find_withtag(CURRENT))

		elif self.box_select_on:
			self.selected = self.c.create_rectangle(self.c.canvasx(event.x), self.c.canvasy(event.y), self.c.canvasx(event.x+1), self.c.canvasy(event.y+1), fill='', outline = 'red')
			self.start_x = self.c.canvasx(event.x)
			self.start_y = self.c.canvasy(event.y)

		elif self.rect_on:
			self.c.create_rectangle(self.c.canvasx(event.x), self.c.canvasy(event.y), self.c.canvasx(event.x+1), self.c.canvasy(event.y+1), fill= self.set_color(self.material))
			self.tag_manager([self.c.find_all()[-1]], material_tag = str(self.material))
			self.start_x = self.c.canvasx(event.x)
			self.start_y = self.c.canvasy(event.y)

		elif self.ruler_on:
			self.c.create_line(self.c.canvasx(event.x), self.c.canvasy(event.y), self.c.canvasx(event.x+1), self.c.canvasy(event.y+1), fill= 'black', width= 5)
			self.tag_manager([self.c.find_all()[-1]], material_tag = str(self.material))
			self.start_x = self.c.canvasx(event.x)
			self.start_y = self.c.canvasy(event.y)
			
		elif self.move_on:
			for i in self.c.find_withtag('selected'):
				self.selected = self.c.coords(i)
				self.tag_manager([i], 'selected', str(event.x - self.selected[0]), str(event.y - self.selected[1]), str(self.selected[2] - event.x), str(self.selected[3] - event.y))
				

	def motion(self, event):
		
		if self.snap_to_grid_on == True:
			if self.rect_on:
				self.c.coords(self.c.find_all()[-1], (self.DEFAULT_GRID_SIZE * self.scale) * round(self.start_x/ (self.DEFAULT_GRID_SIZE * self.scale)), (self.DEFAULT_GRID_SIZE * self.scale) * round(self.start_y/ (self.DEFAULT_GRID_SIZE * self.scale)), (self.DEFAULT_GRID_SIZE * self.scale) * round(self.c.canvasx(event.x)/ (self.DEFAULT_GRID_SIZE * self.scale)), (self.DEFAULT_GRID_SIZE * self.scale) * round(self.c.canvasy(event.y)/ (self.DEFAULT_GRID_SIZE * self.scale)))

			elif self.box_select_on:
				self.c.coords(self.selected, (self.DEFAULT_GRID_SIZE * self.scale) * round(self.start_x/ (self.DEFAULT_GRID_SIZE * self.scale)), (self.DEFAULT_GRID_SIZE * self.scale) * round(self.start_y/ (self.DEFAULT_GRID_SIZE * self.scale)), (self.DEFAULT_GRID_SIZE * self.scale) * round(self.c.canvasx(event.x)/ (self.DEFAULT_GRID_SIZE * self.scale)), (self.DEFAULT_GRID_SIZE * self.scale) * round(self.c.canvasy(event.y)/ (self.DEFAULT_GRID_SIZE * self.scale)))
			
			elif self.ruler_on:
				self.c.coords(self.c.find_all()[-1], (self.DEFAULT_GRID_SIZE * self.scale) * round(self.start_x/ (self.DEFAULT_GRID_SIZE * self.scale)), (self.DEFAULT_GRID_SIZE * self.scale) * round(self.start_y/ (self.DEFAULT_GRID_SIZE * self.scale)), (self.DEFAULT_GRID_SIZE * self.scale) * round(self.c.canvasx(event.x)/ (self.DEFAULT_GRID_SIZE * self.scale)), (self.DEFAULT_GRID_SIZE * self.scale) * round(self.c.canvasy(event.y)/ (self.DEFAULT_GRID_SIZE * self.scale)))

			elif self.move_on:
				for i in self.c.find_withtag('selected'):
					self.c.coords(i, (self.DEFAULT_GRID_SIZE * self.scale) * round((event.x - float(self.c.gettags(i)[1]))/ (self.DEFAULT_GRID_SIZE * self.scale)), (self.DEFAULT_GRID_SIZE * self.scale) * round((event.y - float(self.c.gettags(i)[2]))/ (self.DEFAULT_GRID_SIZE * self.scale)), (self.DEFAULT_GRID_SIZE * self.scale) * round((event.x + float(self.c.gettags(i)[3]))/ (self.DEFAULT_GRID_SIZE * self.scale)), (self.DEFAULT_GRID_SIZE * self.scale) * round((event.y + float(self.c.gettags(i)[4]))/ (self.DEFAULT_GRID_SIZE * self.scale)))

		else:
			if self.rect_on:
				self.c.coords(self.c.find_all()[-1], self.start_x, self.start_y, self.c.canvasx(event.x), self.c.canvasy(event.y))

			elif self.box_select_on:
				self.c.coords(self.selected, self.start_x, self.start_y, self.c.canvasx(event.x), self.c.canvasy(event.y))
			
			elif self.ruler_on:
				self.c.coords(self.c.find_all()[-1], self.start_x, self.start_y, self.c.canvasx(event.x), self.c.canvasy(event.y))

			elif self.move_on:
				for i in self.c.find_withtag('selected'):
					self.c.coords(i, event.x - float(self.c.gettags(i)[1]), event.y - float(self.c.gettags(i)[2]), event.x + float(self.c.gettags(i)[3]), event.y + float(self.c.gettags(i)[4]))

	def release(self, event):
		if self.box_select_on:
			box_selected = []
			for i in self.c.find_overlapping(self.start_x, self.start_y, self.c.canvasx(event.x), self.c.canvasy(event.y)):
				if not self.c.gettags(i):
					box_selected.append(i)
				elif  self.c.gettags(i)[0] != 'grid':
					box_selected.append(i)
			self.c.delete(self.selected)
			del box_selected[-1]
			self.select(selected_list = tuple(box_selected))
			
		self.start_x, self.start_y = None, None
		self.sort_layers()

	def delete_selected(self, _event = None):
		for i in self.c.find_withtag('selected'):
			self.c.delete(i)

	def zoom (self, event):
		if (event.delta == -120):
			self.scale *= 1/1.1
			self.create_grid() 
			for i in self.c.find_all():
				if self.c.gettags(i)[0] != 'grid': 
					self.c.scale(i, 0,0,1/1.1,1/1.1)
		elif (event.delta == 120):
			self.scale *= 1.1
			self.create_grid()
			for i in self.c.find_all():
				if self.c.gettags(i)[0] != 'grid': 
					self.c.scale(i,0,0,1.1,1.1)
		self.sort_layers()

#creates grid, also resizes canvas and redraws grid when called from settings menu
	def create_grid(self):
		for i in self.c.find_withtag('grid'):
			self.c.delete(i)
		self.c.config(width = self.DEFAULT_CANVAS_WIDTH * self.scale, height = self.DEFAULT_CANVAS_HEIGHT * self.scale, scrollregion = (0,0, self.DEFAULT_CANVAS_WIDTH * self.scale, self.DEFAULT_CANVAS_HEIGHT * self.scale))
		for i in range(int(self.DEFAULT_CANVAS_WIDTH / self.DEFAULT_GRID_SIZE)):
			self.c.create_line(i*self.DEFAULT_GRID_SIZE * self.scale, 0, i*self.DEFAULT_GRID_SIZE * self.scale, self.DEFAULT_CANVAS_HEIGHT * self.scale,  width = 1,fill = 'gray', tag = 'grid', state = DISABLED )
		for i in range(int(self.DEFAULT_CANVAS_HEIGHT / self.DEFAULT_GRID_SIZE)):
			self.c.create_line(0, i*self.DEFAULT_GRID_SIZE * self.scale, self.DEFAULT_CANVAS_WIDTH * self.scale, i*self.DEFAULT_GRID_SIZE * self.scale, width =1, fill = 'gray', tag = 'grid', state = DISABLED)

#setting up button functions
	def use_select(self):
		self.activate_button(self.select_button, select_mode = True)
		self.c.config(cursor = 'arrow')

	def use_box_select(self):
		self.activate_button(self.box_select_button, box_select_mode = True)
		self.c.config(cursor = 'cross')

	def use_rect(self):
		self.activate_button(self.rect_button, rect_mode = True)
		self.c.config(cursor = 'cross')

	def use_ruler(self):
		self.activate_button(self.ruler_button, ruler_mode = True)
		self.c.config(cursor = 'cross')

	def use_move(self):
		self.activate_button(self.move_button, move_mode = True)
		self.c.config(cursor = 'hand2')

	def activate_button(self, some_button, select_mode = False, box_select_mode = False, rect_mode = False, ruler_mode = False, move_mode = False):
		self.active_button.config(relief=RAISED)
		some_button.config(relief=SUNKEN)
		self.active_button = some_button
		self.select_on = select_mode
		self.box_select_on = box_select_mode
		self.rect_on = rect_mode
		self.ruler_on = ruler_mode
		self.move_on = move_mode

	def snap_to_grid(self):
		if self.snap_to_grid_on == False:
			self.snap_to_grid_button.config(relief=SUNKEN)
			self.snap_to_grid_on = True
		else:
			self.snap_to_grid_button.config(relief=RAISED)
			self.snap_to_grid_on = False			


#item organisation for selecting items and adding tags
	def select(self, selected_list = ()):
			for i in self.c.find_all():
				if self.c.type(i) == 'rectangle':
					self.c.itemconfig(i, outline = 'black')
				else:
					if self.c.gettags(i)[0] != 'grid':
						self.c.itemconfig(i, fill = 'black')

			for i in self.c.find_withtag('selected'):
				self.tag_manager([i])

			for i in selected_list:
				if self.c.gettags(i)[7] != '':
					for i in self.c.find_withtag(self.c.gettags(i)[7]):
						selected_list = selected_list + (i,)
					

			for i in selected_list:
				if self.c.gettags(i)[6] != 'locked':
					if self.c.type(i) == 'rectangle':
						self.c.itemconfig(i, outline = 'red')
					elif self.c.type(i) == 'line':
						self.c.itemconfig(i, fill = 'red')
					self.tag_manager([i], 'selected')

	def tag_manager(self, item_list = [], selected_tag = '', x1offest = '', y1offset = '', x2offset = '', y2offset = '', material_tag = '' , locked_tag = '', instance_tag = '', group_tags = []):
		for i in item_list:
			if self.c.gettags(i) == ():
				self.c.itemconfig(i, tags = ('','','','','','','',''))
				

			tag_list = (selected_tag, x1offest, y1offset, x2offset, y2offset)

			if self.c.gettags(i)[5] == '':
				tag_list = tag_list + (material_tag,)
			else:
				tag_list = tag_list + (self.c.gettags(i)[5],)

			if locked_tag == 'locked':
				if self.c.gettags(i)[6] == 'locked':
					tag_list = tag_list + ('',)
				else:
					tag_list = tag_list + ('locked',)
			else:
				tag_list = tag_list + (self.c.gettags(i)[6],)

			if self.c.gettags(i)[7] == '':
				tag_list = tag_list + (instance_tag,)
			else:
				tag_list = tag_list + (self.c.gettags(i)[7],)


			tag_list = tag_list + self.c.gettags(i)[8:]
			for j in range(len(group_tags)):
				tag_list = tag_list + (group_tags[j],)
			self.c.itemconfig(i, tags = tag_list)
			#print(self.c.gettags(i))

	def sort_layers(self):
		self.c.tag_raise('P-substrate')
		self.c.tag_raise('n-Well')
		self.c.tag_raise('n+')
		self.c.tag_raise('p+')
		self.c.tag_raise('Metal 1')
		self.c.tag_raise('Poly')
		self.c.tag_raise('Contact')

	def group(self):
		self.group_window = Toplevel(self.root)
		self.group_window.title('group')
		self.text = Label(self.group_window, text = 'Group Name: ')
		self.text.grid(row=0, column=0)
		self.group_name = Entry(self.group_window, bd=5)
		self.group_name.grid(row = 0, column=1, columnspan=2)
		self.create_group_button = Button(self.group_window, text = 'Create Group', command = lambda: self.create_group(self.group_name.get()))
		self.create_group_button.grid(row=1, column=1)

	def create_group(self, groupname):
		if groupname not in self.list_of_groups:
			self.name_of_group = groupname
			self.tag_manager(self.c.find_withtag('selected'), 'selected', group_tags = [self.name_of_group])
			select_group_button = Button(self.layer_frame, text = str(self.name_of_group) , command = lambda: self.select(self.c.find_withtag(select_group_button['text'])))
			select_group_button.grid(sticky = 'we')
			lock_group_button = Button(self.layer_lock_frame, text = 'lock', command = lambda: self.tag_manager(self.c.find_withtag(select_group_button['text']),locked_tag = 'locked'))
			lock_group_button.grid(sticky = 'we')
			if self.group_window:
				self.group_window.destroy()
			self.list_of_groups.append(self.name_of_group)


#calls above function to redraw canvas and grid with inputed values
	def  resize_canvas_menu(self):
		self.group_window = Toplevel(self.root)
		self.group_window.title('canvas size')

		self.text = Label(self.group_window, text = 'width: ')
		self.text.grid(row=0, column=0)
		self.width_value = Entry(self.group_window, bd=5)
		self.width_value.insert(0,self.DEFAULT_CANVAS_WIDTH)
		self.width_value.grid(row = 0, column=1, columnspan=2)

		self.text = Label(self.group_window, text = 'height: ')
		self.text.grid(row=1, column=0)
		self.height_value = Entry(self.group_window, bd=5)
		self.height_value.insert(0,self.DEFAULT_CANVAS_HEIGHT)
		self.height_value.grid(row = 1, column=1, columnspan=2)

		self.text = Label(self.group_window, text = 'grid size: ')
		self.text.grid(row=2, column=0)
		self.grid_size_value = Entry(self.group_window, bd=5)
		self.grid_size_value.insert(0,str(self.DEFAULT_GRID_SIZE))
		self.grid_size_value.grid(row = 2, column=1, columnspan=2)		

		self.resize_canvas_button = Button(self.group_window, text = 'resize canvas', command = self.resize_canvas)
		self.resize_canvas_button.grid(row=3, column=1)

	def resize_canvas (self):
		self.DEFAULT_CANVAS_WIDTH = float(self.width_value.get())
		self.DEFAULT_CANVAS_HEIGHT = float(self.height_value.get())
		self.DEFAULT_GRID_SIZE = float(self.grid_size_value.get())
		self.create_grid()

	def new_file(self):
		start()

	def save_file(self):
		self.filename = asksaveasfilename(defaultextension = '.txt', filetypes = [('text(.txt)','.txt')])

		if self.filename:
			f = open(self.filename, 'w')
			
			f.write(str(self.DEFAULT_CANVAS_HEIGHT))
			f.write('\n')
			f.write(str(self.DEFAULT_CANVAS_WIDTH))
			f.write('\n')
			f.write(str(self.DEFAULT_GRID_SIZE))
			f.write('\n')
			f.write(str(self.scale))
			f.write('\n')

			for i in self.c.find_all():
				if self.c.gettags(i)[0] != 'grid':
					coordsss = self.c.coords(i)
					coordsss =[ i/self.scale for i in coordsss]
					f.write(str(coordsss))
					f.write(str(self.c.gettags(i)[5:]))
					f.write('\n')
			f.close()

	def open_file(self):
		self.filename = askopenfilename()

		for i in self.c.find_all():
			if self.c.gettags(i)[0] != 'grid': 
				self.c.delete(i)

		if self.filename:
			f = open(self.filename, 'r')

			content = f.readlines()
			content = [x.strip() for x in content]

			self.DEFAULT_CANVAS_HEIGHT = float(content[0])
			self.DEFAULT_CANVAS_WIDTH = float(content[1])
			self.DEFAULT_GRID_SIZE = float(content[2])
			self.scale = float(content[3])

			self.create_grid()

			for i in content[4:]:
				coordsss = i.split('[',1)[1]
				coordsss = coordsss.split(']',1)[0]
				coordsss = coordsss.split(', ')

				tagsss = i.split("('",1)[1]
				tagsss = tagsss.split("')",1)[0]
				tagsss = tagsss.split("', '")
				
				

				self.c.create_rectangle(float(coordsss[0]) * self.scale, float(coordsss[1]) * self.scale, float(coordsss[2]) * self.scale, float(coordsss[3]) * self.scale, fill = self.set_color(value = tagsss[0]))
				self.tag_manager([self.c.find_all()[-1]], material_tag = tagsss[0], locked_tag = tagsss[1], group_tags = tagsss[2:])
				for i in range(len(tagsss[2:])):
					self.create_group(tagsss[i+2])
		self.sort_layers()


	def import_file(self):
		self.filename = askopenfilename()

		if self.filename:
			f = open(self.filename, 'r')

			filenameee = str(self.filename).split('/')[-1]
			filenameee = filenameee.split('.')[0]

			if filenameee not in self.list_of_instances:

				self.list_of_instances.append(filenameee)
				self.list_of_instances.append(0)
				setattr(self, filenameee, [])		

				content = f.readlines()
				content = [x.strip() for x in content]

				for i in content[4:]:
					coordsss = i.split('[',1)[1]
					coordsss = coordsss.split(']',1)[0]
					coordsss = coordsss.split(', ')

					tagsss = i.split("('",1)[1]
					tagsss = tagsss.split("')",1)[0]
					tagsss = tagsss.split("', '")

					getattr(self, filenameee).append([coordsss, tagsss])

				instance_button = Button(self.instance_frame, text = filenameee , command = lambda: self.create_instance(filenameee))
				instance_button.grid(sticky = W + E)



	def create_instance(self, instancename):
		if instancename in self.list_of_instances:
			instance_number = self.list_of_instances[self.list_of_instances.index(instancename) + 1]
			self.list_of_instances[self.list_of_instances.index(instancename) + 1] += 1
			data = getattr(self,instancename)
			for i in range(len(data)):
				self.c.create_rectangle(float(data[i][0][0]) * self.scale, float(data[i][0][1]) * self.scale, float(data[i][0][2]) * self.scale, float(data[i][0][3]) * self.scale, fill = self.set_color(data[i][1][0]))
				self.tag_manager([self.c.find_all()[-1]], material_tag = data[i][1][0], instance_tag = instancename + str(instance_number))
		self.sort_layers()

if __name__ == '__main__':
	start()
